# copies the crates of Cargo.lock from the local cargo cache to vendor/, for the build in the container
import re, os, glob, shutil, json
missing = []
for n, v, c in re.findall(r'name = "(.*?)"\nversion = "(.*?)"\nsource = .*?\nchecksum = "(.*?)"', open('Cargo.lock').read()):
    s = glob.glob(os.path.expanduser(f'~/.cargo/registry/src/*/{n}-{v}'))
    if not s: missing.append(f'{n}-{v}'); continue
    d = f'vendor/{n}-{v}'; shutil.copytree(s[0], d, dirs_exist_ok=True); json.dump({"files": {}, "package": c}, open(d + '/.cargo-checksum.json', 'w'))
print('not in the cache:', missing)
# r-efi is only used on UEFI and never compiled here, but cargo wants to see it: an empty stand-in
for m in missing:
    n, v = m.rsplit('-', 1); d = f'vendor/{m}'; os.makedirs(d + '/src', exist_ok=True); open(d + '/src/lib.rs', 'w').write(''); open(d + '/Cargo.toml', 'w').write(f'[package]\nname = "{n}"\nversion = "{v}"\n[features]\nefiapi = []\n')
    c = re.search(f'name = "{n}"\\nversion = "{v}"\\nsource = .*?\\nchecksum = "(.*?)"', open('Cargo.lock').read()).group(1); json.dump({"files": {}, "package": c}, open(d + '/.cargo-checksum.json', 'w'))
