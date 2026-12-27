set -euo pipefail
export RUST_MIN_STACK=67108864 CARGO_PROFILE_RELEASE_LTO=thin CARGO_PROFILE_RELEASE_CODEGEN_UNITS=4
NEW=$PWD; EX=crates/bo-engine/examples
lscpu | grep -i 'model name'
i=0; for h in $(cat .speed-base); do n=$([ $i = 0 ] && echo old || echo base); git fetch -q --depth 1 origin "$h"; git worktree add -q /tmp/$n FETCH_HEAD; git -C /tmp/$n log --oneline -1; cp $EX/speed.rs /tmp/$n/$EX/; i=1; done
for d in $NEW /tmp/base /tmp/old; do (cd $d; cargo build -q --release -p bo-engine --example speed); done
cargo build -q --release -p bo-cli
target/release/bo-cli sample-big /tmp/big-1000.docx --pages 1000 --rich
F="/tmp/big-1000.docx"; for n in layout-02-line-numbers-hyphenation office-38-bao-cao-tai-chinh r13-12-ba-cot-can-bang r13-18-bang-dai-lap-tieu-de-tach-hang r14-05-hyphenation-auto-zone r14-15-footnotes-two-columns; do F="$F $NEW/tests/corpus/doc/$n.docx"; done
for t in plain keep; do
[ $t = keep ] && export MALLOC_TRIM_THRESHOLD_=2000000000 MALLOC_MMAP_THRESHOLD_=2000000000 MALLOC_TOP_PAD_=67108864
for i in 1 2 3 4 5; do
  case $((i % 3)) in 1) O="old base new";; 2) O="new old base";; *) O="base new old";; esac
  for v in $O; do d=/tmp/$v; [ $v = new ] && d=$NEW; (cd $d; target/release/examples/speed $F > /tmp/$t$v$i.txt); done
done; done
python3 - <<'P'
import statistics as s
for t in('plain','keep'):
  R={}
  for v in('old','base','new'):
      for i in range(1,6):
          for l in open(f'/tmp/{t}{v}{i}.txt'):
              n,x=l.rstrip('\n').split('\t');R.setdefault(n,{}).setdefault(v,[]).append(float(x))
  print(f"SPEED {t:56}{'33e5':>9}{'next4':>9}{'new':>9}  new/next4 % (best)   new/33e5 %")
  for n,d in R.items():
      o,b,c=(s.median(d[v]) for v in('old','base','new'))
      print(f"SPEED {n:56}{o:9.3f}{b:9.3f}{c:9.3f}{100*(c/b-1):9.1f} ({100*(min(d['new'])/min(d['base'])-1):5.1f}) {100*(c/o-1):9.1f}")
P
