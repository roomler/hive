#!/bin/bash
# store.sh <name> <sessions> <turns> <calls>: draws past sessions and imports them into a home of their own.
set -u; cd "$(dirname "$0")/.."; H=$PWD/target/release/hive; B=$PWD/target/t606; S=$B/$1; rm -rf "$S"; mkdir -p "$S/home" "$S/profile" "$S/past"
export HIVE_HOME=$S/home; node t606/draw.mjs "$S/past" $2 $3 $4 45; date -u +%T
HIVE_PROBE_LOG=$S/draw.log $H daemon --home "$S/home" > "$S/daemon.log" 2>&1 & P=$!; for i in $(seq 60); do [ -f "$S/home/api.json" ] && break; sleep 1; done
$H setup claude --config-dir "$S/profile" | cut -c1-60; $H import transcripts "$S/past" --no-wait | tail -3; want=$(cat $(find "$S/past" -name '*.jsonl') | wc -l); echo "lines drawn $want"
t0=$SECONDS; last=-1; same=0; while [ $((SECONDS - t0)) -lt ${MOST:-3600} ]; do sleep 20; n=$(node t606/count.mjs "$S/home/hive.db" short 2>/dev/null | head -1); [ "$n" = "$last" ] && same=$((same + 1)) || same=0; last="$n"; [ $(( (SECONDS - t0) / 20 % 6 )) = 0 ] && echo "$((SECONDS - t0)) s $n rss $(awk '/VmRSS/{print $2/1024}' /proc/$P/status) MiB"; [ $same -ge 9 ] && break; done
echo "import ended after $((SECONDS - t0)) s: $last"; $H import transcripts "$S/past" --no-wait | tail -3; $H daemon stop; wait $P; tail -3 "$S/daemon.log"; ls -la "$S/home" | awk '{print $5, $9}' | grep hive.db; node t606/count.mjs "$S/home/hive.db" | head -30
rm -rf "$S/past"
