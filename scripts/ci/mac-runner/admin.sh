#!/bin/bash
# All that `mac-runner.sh setup` and `unsetup` do as administrator, on the Mac. With `print` nothing
# is done and each command is shown.
# admin.sh setup|unsetup ADMIN PUBLIC_KEY LOCK HARMONY_TOOLS [print]
set -euo pipefail
PATH=/usr/bin:/bin:/usr/sbin:/sbin
cd /

action=$1 admin=$2 key=$3 lock=$4 harmony=$5 print=${6:-}
system=''
user=ci
mark="LingXia CI runner" # the full name, by which a user of somebody else's making is told apart
home=$system/Users/$user
runner=$system/Users/Shared/lingxia-ci-runner
shared=$system/Users/Shared/lingxia-build.lock
ours=$system/Library/LingXiaCIRunner
daemon=$system/Library/LaunchDaemons/dev.lingxia.ci-runner.plist
# Below the anchor macOS's own /etc/pf.conf names, so that file stays as it is.
anchor=com.apple/lingxia-ci-runner
ssh_group=com.apple.access_ssh

advice="Turn on Remote Login > (i) > \"Allow full disk access for remote users\", type this again, and turn it off"

fail() { echo "error: $*" >&2; exit 1; }
step() { printf '\n# %s\n' "$*"; }
run() {
  if [[ -n $print ]]; then printf '%q ' "$@"; echo; else "$@"; fi
}
write() { # FILE, its text on stdin
  if [[ -n $print ]]; then echo "write $1:"; sed 's/^/    /'; else cat >"$1"; chmod 644 "$1"; fi
}
# For what depends on the Mac: `print` shows it, as on a Mac without any of it.
when() { [[ -n $print ]] || "$@"; }
no() { ! "$@" >/dev/null 2>&1; }

user_exists() { id -u "$user" >/dev/null 2>&1; }
is_ours() { dscl . -read "/Users/$user" RealName | grep -qF "$mark"; }
in_group() { dseditgroup -o checkmember -m "$user" "$1" >/dev/null 2>&1; }
ssh_is_limited() { dscl . -read "/Groups/$ssh_group" >/dev/null 2>&1; }
reaches_ssh() { nc -z -G 2 127.0.0.1 22 >/dev/null 2>&1; }

if [[ -n $print ]]; then
  admin_home=/Users/$admin
else
  [[ $(id -u) == 0 && ${SUDO_USER:-} == "$admin" && $admin != "$user" ]] || fail "this wants sudo, as $admin"
  admin_home=$(dscl . -read "/Users/$admin" NFSHomeDirectory | awk '{ print $2 }')
  [[ -d $admin_home ]] || fail "$admin has no home"
  if user_exists; then
    is_ours || fail "this Mac has a user $user that setup did not make"
    no in_group admin || fail "$user administers this Mac"
  fi
fi
[[ -z $lock || $lock == /* ]] || lock=$admin_home/${lock#'~/'}
[[ -z $harmony || $harmony == /* ]] || harmony=$admin_home/${harmony#'~/'}

setup() {
  [[ -n $print || -z $lock || (-f $lock && ! -L $lock) ]] || fail "$lock is no plain file on this Mac"
  [[ -n $print || -L $shared || ! -d $shared ]] || fail "$shared is a folder"
  [[ -n $print || -z $harmony || (-x $harmony/bin/ohpm && -x $harmony/bin/hvigorw && -d $harmony/sdk) ]] ||
    fail "$harmony is not the folder of the HarmonyOS command line tools"
  if [[ -z $print ]]; then
    [[ $(uname -m) == arm64 ]] || fail "only a Mac with Apple silicon, as GitHub's are"
    xcrun --sdk iphoneos --show-sdk-path >/dev/null 2>&1 || fail "Xcode with the iOS SDK is missing"
  fi

  step "A standard user of the runner's own, not shown at login. Nobody is told its password."
  if when no user_exists; then
    [[ -n $print || ! -e $home ]] || fail "$home is there without a user $user"
    local password='RANDOM'
    [[ -n $print ]] || password=$(openssl rand -hex 24)
    run sysadminctl -addUser "$user" -fullName "$mark" -shell /bin/bash -password "$password"
    [[ -n $print ]] || user_exists || fail "macOS did not make the user. $advice"
  fi
  run createhomedir -c -u "$user"
  run dscl . -create "/Users/$user" IsHidden 1
  run chmod 700 "$home"

  step "A firewall rule for that user alone: not to this Mac's own services, not to the home network."
  run mkdir -p "$ours"
  local uid=UID_OF_$user
  [[ -n $print ]] || uid=$(id -u "$user")
  # The user's number: at start the rule is loaded before names are known.
  write "$ours/firewall.conf" <<END
home = "{ 127.0.0.0/8 ::1 10.0.0.0/8 172.16.0.0/12 192.168.0.0/16 169.254.0.0/16 100.64.0.0/10 fe80::/10 fc00::/7 }"
block drop out quick proto tcp to \$home flags S/SA user $uid
block drop out quick proto udp to \$home user $uid
END
  write "$daemon" <<END
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
  <key>Label</key><string>$(basename "$daemon" .plist)</string>
  <key>RunAtLoad</key><true/>
  <key>ProgramArguments</key><array>
    <string>/bin/sh</string><string>-c</string>
    <string>/sbin/pfctl -a $anchor -f $ours/firewall.conf; /sbin/pfctl -E</string>
  </array>
</dict></plist>
END
  if when launchctl print "system/$(basename "$daemon" .plist)" >/dev/null 2>&1; then
    run launchctl bootout system "$daemon"
  fi
  run launchctl bootstrap system "$daemon"
  if [[ -z $print ]]; then
    reaches_ssh || fail "Remote Login is off or not on port 22: the rule cannot be tried"
    for _ in 1 2 3 4 5; do
      no sudo -u "$user" nc -z -G 2 127.0.0.1 22 && break
      sleep 1
    done
    no sudo -u "$user" nc -z -G 2 127.0.0.1 22 || fail "the firewall rule has no effect"
  fi

  step "$admin's home closed to other users."
  local mode=MODE_NOW noted=''
  [[ -n $print || ! -e $ours/undo ]] || noted=$(cat "$ours/undo")
  if when no grep -qE "^[0-7]+ $admin_home\$" "$ours/undo"; then
    [[ -n $print ]] || mode=$(stat -f %Lp "$admin_home")
    write "$ours/undo" <<<"${noted:+$noted$'\n'}$mode $admin_home"
  fi
  run chmod 700 "$admin_home"

  if [[ -n $lock ]]; then
    step "A second name for the build lock, outside that home."
    # Everybody may put a link there: -h replaces it instead of going where it leads.
    if [[ -n $print || -L $shared || ! $lock -ef $shared ]]; then run ln -fh "$lock" "$shared"; fi
    run chmod a+r "$shared"
  fi

  if [[ -n $harmony ]]; then
    step "A copy of the HarmonyOS tools that user can read and nobody but root change. It shares the disk of the first."
    run rm -rf "$ours/command-line-tools"
    run cp -cR "$harmony" "$ours/command-line-tools"
    run chown -R root:wheel "$ours/command-line-tools"
    run chmod -R u+w,go-w,a+rX "$ours/command-line-tools"
  fi

  step "ssh for that user, by the key of the machine you type on. Who else has ssh stays as it is."
  if when ssh_is_limited; then run dseditgroup -o edit -a "$user" -t user "$ssh_group"; fi
  # As the user: root must not write along a link in a home jobs can write.
  # shellcheck disable=SC2016
  run sudo -H -u "$user" /bin/bash -c 'umask 077; mkdir -p ~/.ssh; grep -qxF "$1" ~/.ssh/authorized_keys 2>/dev/null || echo "$1" >>~/.ssh/authorized_keys' _ "restrict $key"
}

unsetup() {
  if [[ -z $print ]] && user_exists && [[ -n $(ps -U "$user" -o pid=) ]]; then
    fail "$user still has processes: \`down\` first, or restart the Mac"
  fi

  step "The user with its home, and the runner's folder."
  if when user_exists; then
    if when in_group "$ssh_group"; then run dseditgroup -o edit -d "$user" -t user "$ssh_group"; fi
    run sysadminctl -deleteUser "$user" || true
    [[ -n $print ]] || no user_exists || fail "macOS did not delete the user. $advice"
  fi
  # A job can lock a file.
  if when test -e "$runner"; then
    run chflags -R nouchg "$runner"
    run rm -rf "$runner"
  fi

  step "The firewall rule."
  if when test -e "$daemon"; then
    run launchctl bootout system "$daemon" || true
    run rm -f "$daemon"
  fi
  run pfctl -a "$anchor" -F rules || true

  step "The second name of the lock, and the homes setup closed as they were."
  run rm -f "$shared"
  local mode dir
  if [[ -n $print ]]; then
    run chmod MODE_BEFORE "$admin_home"
  elif [[ -e $ours/undo ]]; then
    while read -r mode dir; do
      if [[ $mode =~ ^[0-7]+$ && -d $dir ]]; then chmod "$mode" "$dir"; fi
    done <"$ours/undo"
  fi
  run rm -rf "$ours"

  echo
  [[ -n $print || ! -e $home ]] || echo "left: $home"
  echo "left: macOS's packet filter stays on until the next restart, without a rule of ours"
}

case $action in
  setup | unsetup) "$action" ;;
  *) fail "unknown: $action" ;;
esac
