# Lines 6 and 17 of walleye's run-82 row.sh (2026-12-28), as they stood; what stood between them is left out.
WT=$1; SD=$2; from=${3:-1}
  sh "$SD/run.sh" "$WT" "$M" "$1" "$SD" "$2" > "$M/run.out" 2> "$M/run.err"; rc=$?
