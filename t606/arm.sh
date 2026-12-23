#!/bin/bash
# arm.sh <store> <name> [VAR=..]... -- k=v...: one play over a copy of a drawn store.
set -u; cd "$(dirname "$0")/.."; H=$PWD/target/release/hive; B=$PWD/target/t606; from=$B/$1; name=$2; shift 2; envs=(); while [ "${1:-}" ] && [ "$1" != -- ]; do envs+=("$1"); shift; done; [ $# -gt 0 ] && shift
W=$B/run-$name; rm -rf "$W"; mkdir -p "$W"; cp -r --reflink=auto "$from/home" "$W/home"; mkdir -p "$W/profile"; rm -rf "$W/home/setup"
echo "== $name (${envs[*]:-main}) $* $(date -u +%T) load $(cut -d' ' -f1-3 /proc/loadavg)"
HIVE_HOME=$W/home $H setup claude --config-dir "$W/profile" | tail -1 | tail -c 60
env "${envs[@]}" node t606/play.mjs $H "$W/home" "$W/profile" "$W/probe.log" "$@"
node t606/sum.mjs "$W/probe.log"; node t606/count.mjs "$W/home/hive.db" 2>/dev/null | grep -E "EVENTS|again [1-9]"
grep -oE "took [0-9]+ hooks from" "$W/probe.log.daemon" | awk '{n+=$2; c++} END {print "through the spool", n+0, "in", c+0, "drains"}'; grep -vE "took [0-9]+ hooks|was named as the harness" "$W/probe.log.daemon" | cut -c1-200 | sort | uniq -c | sort -rn | head -8
cp "$W/probe.log" "$B/log-$name.txt"; rm -rf "$W"
