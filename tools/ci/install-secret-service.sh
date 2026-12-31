#!/usr/bin/env bash
# Installs the secret service of the store tests of the vault on a runner of Linux: gnome-keyring
# and dbus. Where both of their programs are there already, it fetches nothing.
#
# A source of packages that does not answer can hold apt-get for as long as the job lasts, in spite
# of apt's own limits: on 2026-12-31 a job of the tests stood 45 minutes in `apt-get update`. So
# each call has a limit here, after which it is ended, and killed where it does not end, and the
# update and the install are tried three times. A killed call can leave a package half configured,
# which is put right before the next try. After the last try the script fails.
#
# Run: bash tools/ci/install-secret-service.sh. It needs sudo. The limits can be set through the
# variables below, in seconds, as its tests do. Whoever raises one looks at the `timeout-minutes` of
# the steps that run it, which stand a little above the sum of all tries: a test holds the two.
set -uo pipefail

update_limit=${APT_UPDATE_LIMIT:-120}
install_limit=${APT_INSTALL_LIMIT:-180}
repair_limit=${APT_REPAIR_LIMIT:-60}
kill_after=${APT_KILL_AFTER:-10}
pause=${APT_PAUSE:-5}
tries=3

# Dpkg::Use-Pty=0 keeps dpkg in the process group of apt-get, so that a kill reaches both. With a
# terminal of its own dpkg would live on and hold the lock of the packages.
options=(
  -o Acquire::http::Timeout=15
  -o Acquire::https::Timeout=15
  -o Acquire::Retries=2
  -o DPkg::Lock::Timeout=30
  -o Dpkg::Use-Pty=0
)

# The first of the two programs that is missing, or nothing.
missing() {
  local program
  for program in gnome-keyring-daemon dbus-daemon; do
    command -v "$program" > /dev/null || { echo "$program"; return; }
  done
}

# Runs a command as root within a limit, and says in `why` how it failed. `timeout` runs as root
# itself, since it could not end a process of root otherwise. It ends with 124 where the command
# ended at the first signal, and with 137 where it had to be killed.
why=''
bounded() {
  local name=$1 limit=$2 code=0
  shift 2
  sudo timeout --kill-after="$kill_after" "$limit" "$@" < /dev/null || code=$?
  case $code in
    0) return 0 ;;
    124 | 137) why="$name did not end within $limit seconds" ;;
    *) why="$name ended with code $code" ;;
  esac
  return 1
}

install() {
  bounded 'apt-get update' "$update_limit" apt-get "${options[@]}" update || return 1
  bounded 'apt-get install' "$install_limit" \
    apt-get "${options[@]}" install --yes --no-install-recommends gnome-keyring dbus || return 1
  local program
  program=$(missing)
  [ -z "$program" ] || { why="apt-get install ended well, and $program is not there"; return 1; }
}

if [ -z "$(missing)" ]; then
  echo 'The secret service is there already: nothing is fetched.'
  exit 0
fi
for ((try = 1; try <= tries; try++)); do
  if install; then
    echo "Try $try of $tries installed the secret service."
    exit 0
  fi
  echo "Try $try of $tries failed: $why."
  if ((try < tries)); then
    sleep "$pause"
    # Where this fails too, the next try says what is wrong.
    bounded 'dpkg --configure -a' "$repair_limit" dpkg --configure -a || echo "Before the next try: $why."
  fi
done
echo "The secret service of the store tests could not be installed in $tries tries: $why." >&2
exit 1
