#!/bin/sh
# Linux dm-flakey power-cut harness for Lotaki storage verification.
#
# Usage:
#   tools/power-cut/dm-flakey.sh --fs <ext4|xfs> --image-mb <N> \
#       --work-dir <dir> --workload <cmd> --verify <cmd>
#
# Exit codes:
#   0  --verify succeeded after power-cut simulation and remount.
#   1  --workload or --verify failed, or silent loss was detected.
#   2  Invalid arguments or missing Linux prerequisites (dmsetup, losetup, root).
set -eu

fs=''
image_mb=''
work_dir=''
workload=''
verify=''

usage() {
    echo "usage: $0 --fs <ext4|xfs> --image-mb <N> --work-dir <dir> --workload <cmd> --verify <cmd>" >&2
    exit 2
}

while [ "$#" -gt 0 ]; do
    case "$1" in
        --fs)
            [ "$#" -ge 2 ] || usage
            fs=$2
            shift 2
            ;;
        --image-mb)
            [ "$#" -ge 2 ] || usage
            image_mb=$2
            shift 2
            ;;
        --work-dir)
            [ "$#" -ge 2 ] || usage
            work_dir=$2
            shift 2
            ;;
        --workload)
            [ "$#" -ge 2 ] || usage
            workload=$2
            shift 2
            ;;
        --verify)
            [ "$#" -ge 2 ] || usage
            verify=$2
            shift 2
            ;;
        --help|-h)
            usage
            ;;
        *)
            echo "error: unknown argument: $1" >&2
            usage
            ;;
    esac
done

[ -n "$fs" ] || usage
[ -n "$image_mb" ] || usage
[ -n "$work_dir" ] || usage
[ -n "$workload" ] || usage
[ -n "$verify" ] || usage

case "$fs" in
    ext4|xfs) ;;
    *)
        echo "error: --fs must be ext4 or xfs" >&2
        exit 2
        ;;
esac

case "$image_mb" in
    ''|*[!0-9]*|0)
        echo "error: --image-mb must be a positive integer" >&2
        exit 2
        ;;
esac

if [ "$(id -u)" -ne 0 ]; then
    echo "error: dm-flakey power-cut harness requires root" >&2
    exit 2
fi

for tool in dmsetup losetup mount umount; do
    if ! command -v "$tool" >/dev/null 2>&1; then
        echo "error: missing required Linux tool: $tool" >&2
        exit 2
    fi
done

if [ "$fs" = "ext4" ]; then
    mkfs_tool=mkfs.ext4
else
    mkfs_tool=mkfs.xfs
fi
if ! command -v "$mkfs_tool" >/dev/null 2>&1; then
    echo "error: missing required filesystem tool: $mkfs_tool" >&2
    exit 2
fi

mkdir -p "$work_dir"
img="$work_dir/disk.img"
mnt="$work_dir/mnt"
mkdir -p "$mnt"

loopdev=''
dm_name="lotaki_flakey_$$"
dm_dev="/dev/mapper/$dm_name"
dm_active=0
mounted=0

cleanup() {
    set +e
    if [ "$mounted" -eq 1 ]; then
        umount "$mnt" >/dev/null 2>&1
    fi
    if [ "$dm_active" -eq 1 ]; then
        dmsetup remove "$dm_name" >/dev/null 2>&1
    fi
    if [ -n "$loopdev" ]; then
        losetup -d "$loopdev" >/dev/null 2>&1
    fi
}
trap cleanup EXIT

dd if=/dev/zero of="$img" bs=1M count="$image_mb" >/dev/null 2>&1
loopdev=$(losetup --find --show "$img")
sectors=$((image_mb * 2048))

if [ "$fs" = "ext4" ]; then
    mkfs.ext4 -F -q "$loopdev"
else
    mkfs.xfs -f -q "$loopdev"
fi

# Start with writes passing through normally, then switch to drop_writes to cut power.
dmsetup create "$dm_name" --table "0 $sectors flakey $loopdev 0 3600 0"
dm_active=1
mount "$dm_dev" "$mnt"
mounted=1

export LOTAKI_POWER_CUT_MOUNT="$mnt"
if ! sh -c "$workload"; then
    echo "error: workload failed before power cut" >&2
    exit 1
fi

# Simulate sudden power loss by dropping subsequent unflushed writebacks.
dmsetup suspend --nolockfs "$dm_name"
dmsetup load "$dm_name" --table "0 $sectors flakey $loopdev 0 0 3600 1 drop_writes"
dmsetup resume "$dm_name"
umount "$mnt"
mounted=0

# Restore linear pass-through and remount so the filesystem replays its journal.
dmsetup suspend "$dm_name"
dmsetup load "$dm_name" --table "0 $sectors linear $loopdev 0"
dmsetup resume "$dm_name"
mount "$dm_dev" "$mnt"
mounted=1

if ! sh -c "$verify"; then
    echo "error: verify failed after remount" >&2
    exit 1
fi

exit 0
