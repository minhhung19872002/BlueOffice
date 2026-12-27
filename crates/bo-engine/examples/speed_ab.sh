set -euo pipefail
export RUST_MIN_STACK=67108864 CARGO_PROFILE_RELEASE_LTO=thin CARGO_PROFILE_RELEASE_CODEGEN_UNITS=4 CARGO_PROFILE_RELEASE_DEBUG=1 CARGO_PROFILE_RELEASE_STRIP=none
sudo apt-get update -qq || true; sudo apt-get install -y -qq valgrind > /dev/null
NEW=$PWD; EX=crates/bo-engine/examples; i=0
for h in $(cat .speed-base); do n=$([ $i = 0 ] && echo old || echo base); git fetch -q --depth 1 origin "$h"; git worktree add -q /tmp/$n FETCH_HEAD; cp $EX/keyprof.rs /tmp/$n/$EX/; i=1; done
for d in $NEW /tmp/base /tmp/old; do (cd $d; cargo build -q --release -p bo-engine --example keyprof); done
run() { # version name
  d=/tmp/$1; [ $1 = new ] && d=$NEW
  (cd $d; valgrind --tool=callgrind --collect-atstart=no '--toggle-collect=*timed_key*' --callgrind-out-file=/tmp/$1.$2.cg target/release/examples/keyprof $2 > /dev/null 2>&1)
  for inc in yes no; do callgrind_annotate --inclusive=$inc --threshold=100 --show-percs=no --auto=no /tmp/$1.$2.cg > /tmp/$1.$2.$inc.txt; done
}
callers() { # who calls memcpy
  callgrind_annotate --tree=caller --inclusive=yes --threshold=100 --show-percs=no --auto=no /tmp/$1.$2.cg | awk '/^ *[0-9,]+ .*\*.*mem(cpy|move)_/{print b; b=""; next} /^ *$/{b="";next} {b=b"\n"$0}' | sort -t' ' -k1 | sed 's/,//g' | sort -rn | head -14 | cut -c1-170
}
for n in type_char enter type_char_worst_case; do for v in old base new; do run $v $n & done; wait; done
for n in enter type_char_worst_case; do for v in old new; do echo "CALLERS $n $v"; callers $v $n || true; done; done
python3 - <<'P'
import re
def load(v,n,inc):
    d={}
    for l in open(f'/tmp/{v}.{n}.{inc}.txt',errors='replace'):
        m=re.match(r' *([0-9,]+) +(.*)',l)
        if not m: continue
        c=int(m[1].replace(',',''));f=m[2]
        f=re.sub(r' \[[^]]*\]$','',f);f=re.sub(r'^\S*?:(?=[^:])','',f,count=1) if inc=='yes' else re.sub(r'^\S*/','',f)
        d[f]=max(d.get(f,0),c) if inc=='yes' else d.get(f,0)+c
    return d
for n in('type_char','enter','type_char_worst_case'):
    for inc in('yes','no'):
        o,b,c=(load(v,n,inc) for v in('old','base','new'))
        t=c.get('PROGRAM TOTALS',1)
        print(f"PROF {n} inclusive={inc} totals old {o.get('PROGRAM TOTALS')} base {b.get('PROGRAM TOTALS')} new {t}")
        for title,a in(('new-base',b),('base-old',o)):
            z=c if title=='new-base' else b
            print('  --',title)
            for k in sorted(set(a)|set(z),key=lambda k:-abs(z.get(k,0)-a.get(k,0)))[:28]:
                print(f"  {z.get(k,0)-a.get(k,0):>11} {a.get(k,0):>11} {z.get(k,0):>11} {k[:130]}")
P
