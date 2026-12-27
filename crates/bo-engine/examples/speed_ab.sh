set -euo pipefail
export RUST_MIN_STACK=67108864 CARGO_PROFILE_RELEASE_LTO=thin CARGO_PROFILE_RELEASE_CODEGEN_UNITS=4 CARGO_PROFILE_RELEASE_DEBUG=1 CARGO_PROFILE_RELEASE_STRIP=none
sudo apt-get update -qq || true; sudo apt-get install -y -qq valgrind > /dev/null
NEW=$PWD; OLD=/tmp/old
git fetch -q --depth 1 origin "$(head -1 .speed-base)"; git worktree add -q $OLD FETCH_HEAD
cp crates/bo-engine/examples/keyprof.rs $OLD/crates/bo-engine/examples/
for d in $NEW $OLD; do (cd $d; cargo build -q --release -p bo-engine --example keyprof); done
run() { # version name
  d=$NEW; [ $1 = old ] && d=$OLD
  T='--collect-atstart=no --toggle-collect=*timed_key*'; [ $2 = layout ] && T=''
  (cd $d; valgrind --tool=callgrind $T --callgrind-out-file=/tmp/$1.$2.cg target/release/examples/keyprof $2 > /dev/null 2>&1)
}
for n in type_char enter type_char_worst_case; do run old $n & run new $n & done; wait
for n in type_char enter type_char_worst_case; do for v in old new; do
  for inc in yes no; do echo "PROF $v $n inclusive=$inc"
  callgrind_annotate --inclusive=$inc --threshold=99 --show-percs=no --auto=no /tmp/$v.$n.cg | grep -E '^ *[0-9,]+ ' | cut -c1-190 | head -$([ $inc = yes ] && echo 75 || echo 45); done
done; done
