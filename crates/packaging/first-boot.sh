#!/bin/sh
# =============================================================================
#  rhtn-first-boot -- a launched machine's node, fetched and started, with
#  what happened written where its operator's client reads it.
#
#    rhtn-first-boot <image>     at first boot, from the script the machine
#                                runs once (`rhtn_launch::user_data`)
#    rhtn-first-boot             again, for the image the first run named
#
#  **Why it is a program and not three lines of that script** [author,
#  2026-11-28]. An operator whose only window on their machine is their
#  client was told a node "did not start" and handed an ssh command to find
#  out why. A mirror or a registry that fails once is not a reason for a
#  machine to come up with no node, so each step that reaches the network is
#  tried a bounded number of times with a pause that lengthens; and a step
#  that still fails says which it was and the last line it printed, in one
#  file the client reads over the machine's own ssh
#  (`rhtn_launch::silence::boot`).
#
#  **The record is one line**: `installing-engine`, `pulling-image`,
#  `starting-node`, `started`, or `failed:<step> <the step's last line>`.
#  It is written whole and renamed into place, so a reader never sees half
#  of one. It is the machine's and not the node's: outside the node's state,
#  which a move carries to another machine.
# =============================================================================
set -u

# where the record is kept; a test names its own
DIR="${RHTN_BOOT_DIR:-/var/lib/rhtn-boot}"
# the pause the retries lengthen from, in seconds; a test names none
PAUSE="${RHTN_BOOT_PAUSE:-20}"
STATUS="$DIR/status"
mkdir -p "$DIR"

IMAGE="${1:-}"
if [ -z "$IMAGE" ]; then IMAGE="$(cat "$DIR/image" 2> /dev/null || true)"; fi
if [ -z "$IMAGE" ]; then echo "rhtn-first-boot: no image named and none recorded" >&2; exit 2; fi
printf '%s\n' "$IMAGE" > "$DIR/image"

say() { printf '%s\n' "$*" > "$STATUS.new" && mv "$STATUS.new" "$STATUS"; }

# the last line a step printed, as one line of plain text a client can show
last() { tail -n 1 "$1" 2> /dev/null | tr -d '\r' | tr -c '[:print:]\n' '?' | cut -c1-200; }

# tries <n> <log> <command...>: until it succeeds or n attempts are spent,
# pausing 20 s, then 40 s, then 60 s between them
tries() {
  n="$1"; log="$2"; shift 2
  i=1
  while ! "$@" > "$log" 2>&1; do
    [ "$i" -ge "$n" ] && return 1
    sleep $((i * PAUSE))
    i=$((i + 1))
  done
}

say installing-engine
if ! command -v podman > /dev/null 2>&1; then
  DEBIAN_FRONTEND=noninteractive
  export DEBIAN_FRONTEND
  tries 4 "$DIR/engine.log" sh -c 'apt-get update && apt-get install -y podman' \
    || { say "failed:engine $(last "$DIR/engine.log")"; exit 1; }
fi

say pulling-image
tries 4 "$DIR/pull.log" podman pull "$IMAGE" \
  || { say "failed:pull $(last "$DIR/pull.log")"; exit 1; }

say starting-node
# a run before this one may have left a container that never served
podman rm -f rhtnd > /dev/null 2>&1 || true
if ! podman run -d --name rhtnd --restart=always --network=host \
    -v /var/lib/rhtn:/var/lib/rhtn "$IMAGE" > "$DIR/start.log" 2>&1; then
  say "failed:start $(last "$DIR/start.log")"
  exit 1
fi
# a node that refuses its configuration exits at once, and says why
sleep "$((PAUSE / 4))"
if [ "$(podman inspect -f '{{.State.Running}}' rhtnd 2> /dev/null)" = true ]; then
  say started
else
  podman logs --tail 1 rhtnd > "$DIR/exited.log" 2>&1 || true
  say "failed:exited $(last "$DIR/exited.log")"
  exit 1
fi
