#!/bin/sh
# The locus tmux session: one window per view, created when missing (locus.tmux).
#   locus-session.sh ensure          create the session and any missing window
#   locus-session.sh select <view>   ensure, then show that view (home|calendar|mail|fix)
# Quitting a view closes its window; its Alt key brings it back.
set -e
here=$(cd "$(dirname "$0")" && pwd)
repo=$(cd "$here/../../.." && pwd)

opt() { tmux show -gqv "$1"; }
state=$(opt @locus-state-dir); state=${state:-$HOME/.local/state/locus}
case $state in "~"*) state=$HOME${state#\~} ;; esac
bin=$(opt @locus-tui-bin); bin=${bin:-$repo/target/release/locus-tui}
# kairos from the same build as locus-tui (L8): this checkout's release build when there is one
# (`cargo build --release -p locus-tui -p kairos-cli`), else the one on PATH.
kairos=$(opt @locus-kairos-cmd)
if [ -z "$kairos" ]; then
    if [ -x "$repo/target/release/kairos" ]; then kairos="'$repo/target/release/kairos' tui"; else kairos="kairos tui"; fi
fi
# keryx likewise (moved in on 26 Oct): this checkout's release build, else the one on PATH.
keryx=$(opt @locus-keryx-cmd)
if [ -z "$keryx" ]; then
    if [ -x "$repo/target/release/keryx" ]; then keryx="'$repo/target/release/keryx'"; else keryx=keryx; fi
fi

command_for() {
    case $1 in
        home) echo "LOCUS_IN_SESSION=1 LOCUS_STATE_DIR='$state' '$bin' home" ;;
        calendar) echo "$kairos" ;;
        mail) echo "$keryx" ;;
        # A Claude chat for quick fixes to the other views; its brief is fix-chat.md (2 Nov).
        fix) echo "cd '$repo' && claude --name locus-fix --append-system-prompt \"\$(cat '$here/fix-chat.md')\"" ;;
        *) echo "locus-session.sh: no view '$1' (home|calendar|mail|fix)" >&2; exit 2 ;;
    esac
}

# A view that fails keeps its window open on the error (keryx with no config exits at once,
# and a window that vanishes says nothing); a clean quit still closes it.
window_for() {
    echo "$(command_for "$1") || { echo; echo \"$1 exited with an error · Enter closes this window\"; read _; }"
}

# Every window this script starts carries @locus-view. tmux-resurrect restores windows by name
# but not user options, and restores a pane it has no rule for as a bare shell: so a view window
# WITHOUT the mark is one resurrect brought back, and is respawned with its real command.
ensure() {
    if ! tmux has-session -t =locus 2>/dev/null; then
        tmux new-session -d -s locus -n home "$(window_for home)"
        tmux set -w -t "=locus:=home" @locus-view home
    fi
    # A blank line under the tab bar, in the locus session only, for every view in it (round 2f:
    # the header looked "crowded so close to the tmux tabs"). A second status line, left empty.
    # Setting one line of a session's status-format makes the whole list session-level, so the
    # first line (the tab bar) is copied from the global one or it comes out blank (22 Oct).
    tmux set -t locus: status 2
    tmux set -t locus: 'status-format[0]' "$(tmux show -gv 'status-format[0]')"
    tmux set -t locus: 'status-format[1]' ''
    # The Project window went on 13 Nov (cleanup C3): a project is its own tmux session now.
    # One left from before is closed, so it cannot hold an index the views below want.
    if tmux list-windows -t =locus -F '#{window_name}' | grep -qx project; then
        tmux kill-window -t "=locus:=project"
    fi
    base=$(tmux show -gv base-index)
    i=0
    for view in home calendar mail fix; do
        mark=$(tmux list-windows -t =locus -F '#{window_name} #{@locus-view}' | awk -v v="$view" '$1==v{print $2; exit}')
        if ! tmux list-windows -t =locus -F '#{window_name}' | grep -qx "$view"; then
            tmux new-window -d -t "=locus:$((base + i))" -n "$view" "$(window_for "$view")" 2>/dev/null \
                || tmux new-window -d -a -t "=locus:" -n "$view" "$(window_for "$view")"
            tmux set -w -t "=locus:=$view" @locus-view "$view"
        elif [ -z "$mark" ]; then
            # respawn-PANE, never respawn-window -k: tmux 3.8 frees the window's panes and an
            # attached client's cached redraw scene still points at them, so the next redraw
            # crashed the whole server (8 Dec, after a reboot: every terminal closed, three times;
            # tmux issue 5757, fixed after 3.8). A view is one pane: any other is closed first.
            tmux kill-pane -a -t "=locus:=$view.{top-left}" 2>/dev/null || true
            tmux respawn-pane -k -t "=locus:=$view.{top-left}" "$(window_for "$view")"
            tmux set -w -t "=locus:=$view" @locus-view "$view"
        fi
        i=$((i + 1))
    done
    # Put the views back in order: with renumber-windows on, closing one shifts the rest down,
    # so the recreated one lands at the end (21 Oct: home came back after the next view).
    i=0
    for view in home calendar mail fix; do
        at=$(tmux list-windows -t =locus -F '#{window_index} #{window_name}' | awk -v v="$view" '$2==v{print $1; exit}')
        want=$((base + i))
        if [ -n "$at" ] && [ "$at" != "$want" ]; then
            if tmux list-windows -t =locus -F '#{window_index}' | grep -qx "$want"; then
                tmux swap-window -d -s "=locus:$at" -t "=locus:$want"
            else
                tmux move-window -s "=locus:$at" -t "=locus:$want"
            fi
        fi
        i=$((i + 1))
    done
}

# The attach hook and an Alt key fire together when a client lands on locus and presses one at
# once; two unlocked ensures each create the missing window, and then neither can name it.
locked_ensure() {
    tmux wait-for -L locus-ensure
    ensure || { tmux wait-for -U locus-ensure; exit 1; }
    tmux wait-for -U locus-ensure
}

case ${1:-ensure} in
    ensure) locked_ensure ;;
    # From the attach hooks (locus.tmux): a client landing on locus revives what a restart left.
    landed) [ "${2:-}" = locus ] && locked_ensure; true ;;
    select) command_for "${2:-}" >/dev/null; locked_ensure; tmux select-window -t "=locus:=$2" ;;
    *) echo "usage: locus-session.sh ensure | select <home|calendar|mail|fix>" >&2; exit 2 ;;
esac
