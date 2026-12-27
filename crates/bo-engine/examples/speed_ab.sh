set -euo pipefail
export RUST_MIN_STACK=67108864 CARGO_PROFILE_RELEASE_LTO=thin CARGO_PROFILE_RELEASE_CODEGEN_UNITS=4 CARGO_PROFILE_BENCH_LTO=thin CARGO_PROFILE_BENCH_CODEGEN_UNITS=4
NEW=$PWD; OLD=/tmp/old; BASE=33e5ffd1
lscpu | grep -i 'model name'
git fetch -q --depth 1 origin "$(cat .speed-base)"; git worktree add -q $OLD FETCH_HEAD; git -C $OLD log --oneline -1
cp crates/bo-engine/examples/speed.rs $OLD/crates/bo-engine/examples/
for d in $NEW $OLD; do (cd $d; cargo build -q --release -p bo-engine --example speed; cargo build -q --release -p bo-cli; cargo bench -q -p bo-layout --no-run; cargo bench -q -p bo-engine --bench doc_typing --no-run); done
target/release/bo-cli sample-big /tmp/big-1000.docx --pages 1000 --rich
F="/tmp/big-1000.docx"; for n in layout-02-line-numbers-hyphenation office-01-cong-van office-38-bao-cao-tai-chinh office-08-anh-trong-bang r13-12-ba-cot-can-bang r13-13-anh-bao-vuong-cuoi-trang r13-18-bang-dai-lap-tieu-de-tach-hang r14-05-hyphenation-auto-zone r14-15-footnotes-two-columns; do F="$F $NEW/tests/corpus/doc/$n.docx"; done
for i in 1 2 3 4 5 6; do
  if [ $((i % 2)) = 1 ]; then O="old new"; else O="new old"; fi
  for v in $O; do d=$NEW; [ $v = old ] && d=$OLD; (cd $d; target/release/examples/speed $F > /tmp/$v$i.txt); done
done
python3 - <<'P'
import statistics as s
R={}
for v in('old','new'):
    for i in range(1,7):
        for l in open(f'/tmp/{v}{i}.txt'):
            n,x=l.rstrip('\n').split('\t');R.setdefault(n,{}).setdefault(v,[]).append(float(x))
print(f"{'':52}{'before':>10}{'after':>10}{'median %':>10}{'best %':>10}")
for n,d in R.items():
    a,b=s.median(d['old']),s.median(d['new']);c,e=min(d['old']),min(d['new'])
    print(f"SPEED {n:46}{a:10.3f}{b:10.3f}{100*(b/a-1):10.1f}{100*(e/c-1):10.1f}")
P
for i in 1 2; do for v in old new; do d=$NEW; [ $v = old ] && d=$OLD; echo "BENCH $v"; (cd $d; cargo bench -q -p bo-layout; cargo bench -q -p bo-engine --bench doc_typing) 2>&1 | grep -E 'time:|pages' ; done; done
