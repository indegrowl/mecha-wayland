#!/usr/bin/env bash
# Bench the old app against the kernel on the Comet, by hand (never on CI).
#
#   scripts/bench-comet.sh [FILTER]      (or: just bench-comet [FILTER])
#
# Checks the Comet is awake and quiet, cross-builds kernel-bench twice
# (features `old` and `new`), runs old then new back to back on the Comet
# saving them as criterion baselines `old` and `kernel` in a throwaway
# directory, and prints new/old ratios. FILTER is
# criterion's benchmark name filter. Nothing is kept on the Comet afterwards.
#
# Env:
#   COMET           host (default comet.local)
#   COMET_USER      ssh user (default mecha)
#   COMET_SSH_OPTS  extra ssh options (default -o HostKeyAlias=192.168.1.11)
#   QUIET_CPU       refuse if the Comet's CPU is this % busy or more over a
#                   2 s sample (default 10). Not the load average: the idle
#                   Comet sits at load ~1.1 with 0% CPU busy.
#   FORCE=1         skip the CPU check (never the screen check)
# Output: the session log and criterion data in target/bench-comet/.
set -euo pipefail
cd "$(dirname "$0")/.."

COMET=${COMET:-comet.local}
COMET_USER=${COMET_USER:-mecha}
COMET_SSH_OPTS=${COMET_SSH_OPTS:--o HostKeyAlias=192.168.1.11}
QUIET_CPU=${QUIET_CPU:-10}
FILTER=("$@")
TARGET=aarch64-unknown-linux-gnu
OUT=target/bench-comet
STAMP=$(date +%Y%m%d-%H%M%S)
LOCK=/run/user/$(id -u)/vktory-lock/build.lock

# shellcheck disable=SC2086 # COMET_SSH_OPTS is a list of options.
remote() { ssh $COMET_SSH_OPTS "$COMET_USER@$COMET" "$@"; }
# shellcheck disable=SC2086
to_comet() { rsync -a -e "ssh $COMET_SSH_OPTS" "$@"; }

mkdir -p "$OUT"
LOG=$OUT/$STAMP.txt
exec > >(tee "$LOG") 2>&1

screen_on() { remote 'cat /sys/class/drm/card*-DSI-*/dpms 2>/dev/null' | grep -qx On; }

# Checks the Comet is reachable, awake and quiet; run before the builds (fail
# fast) and again right before the benches (the builds can take minutes).
check_comet() {
    echo "== Comet checks ($COMET)"
    remote true || { echo "can't ssh to $COMET_USER@$COMET"; exit 1; }
    if ! screen_on; then
        echo "Comet screen is off (asleep?): wake it, then rerun"
        exit 1
    fi
    # Percent of CPU time busy (not idle or iowait) across all cores over 2 s.
    busy=$(remote 'a=($(head -1 /proc/stat)); sleep 2; b=($(head -1 /proc/stat))
        t=0; for i in 1 2 3 4 5 6 7 8; do t=$((t + b[i] - a[i])); done
        idle=$(( b[4] - a[4] + b[5] - a[5] )); echo $(( 100 * (t - idle) / t ))')
    if [ "${FORCE:-0}" != 1 ] && [ "$busy" -ge "$QUIET_CPU" ]; then
        echo "Comet is busy: CPU ${busy}% busy (limit ${QUIET_CPU}%; FORCE=1 to run anyway)"
        remote 'ps -eo pcpu,comm --sort=-pcpu | head -6'
        exit 1
    fi
    echo "awake, CPU ${busy}% busy"
}
check_comet

# Builds the bench binary for one side and copies it to $OUT/kernel-bench-SIDE.
build() {
    local side=$1 json exe
    echo "== Building $side"
    json=$OUT/build-$side.json
    run_locked cross bench -p kernel-bench --features "$side" --no-run \
        --target "$TARGET" --message-format=json > "$json"
    # cross also prints rustup chatter on stdout: keep only the JSON lines.
    exe=$(grep '^{' "$json" | jq -r 'select(.reason == "compiler-artifact" and .target.name == "kernel"
                        and (.target.kind | index("bench"))) | .executable' | tail -1)
    [ -n "$exe" ] && [ "$exe" != null ] || { echo "no bench executable in $json"; exit 1; }
    # cross reports paths inside its container, where target/ is /target.
    [ -f "$exe" ] || exe=target/${exe#/target/}
    [ -f "$exe" ] || { echo "bench executable not found: $exe"; exit 1; }
    cp "$exe" "$OUT/kernel-bench-$side"
}
run_locked() {
    if [ -d "$(dirname "$LOCK")" ]; then flock "$LOCK" "$@"; else "$@"; fi
}
build old
build new

check_comet

RUN=kernel-bench/run-$STAMP
cleanup() { remote "rm -rf ~/$RUN" || true; }
trap cleanup EXIT

echo "== Running on the Comet ($RUN)"
remote "mkdir -p ~/$RUN"
to_comet "$OUT/kernel-bench-old" "$OUT/kernel-bench-new" "$COMET_USER@$COMET:$RUN/"
remote "cd ~/$RUN && CRITERION_HOME=\$PWD/criterion ./kernel-bench-old --bench --save-baseline old ${FILTER[*]@Q}"
remote "cd ~/$RUN && CRITERION_HOME=\$PWD/criterion ./kernel-bench-new --bench --save-baseline kernel ${FILTER[*]@Q}"

if ! screen_on; then
    echo "Comet screen went off during the run: these numbers are not comparable, rerun"
    exit 1
fi

echo "== new/old"
to_comet "$COMET_USER@$COMET:$RUN/criterion/" "$OUT/criterion-$STAMP/"
python3 scripts/bench-ratios.py "$OUT/criterion-$STAMP"
echo "log: $LOG"
