#!/bin/bash
# s3all.sh <tag> [threads] : a failed flush at every place, for both variants, and the controls. Results in results/<tag>-s3-*.txt
cd "$(dirname "$0")"; export J=${2:-5}; C=DDSDfDDrDDhDDSDcDDSfrtDmDDgDDiD; A=DDSDSDDDDSDDDDDDSSSDDDSDDgDDDDDSSDDDDD
for e in L R; do ./s3.sh $1 $e - $C; done
for e in l r; do ./s3.sh $1 $e - $A; done                                            # background threads and small limits
for e in L R; do REACT=again ./s3.sh $1 $e E $C -ctl-E; REACT=reopen ./s3.sh $1 $e R $C -ctl-R; REACT="crash reopen" ./s3.sh $1 $e O $C -ctl-O; done; echo done > ${WORK:-.}/s3.done
