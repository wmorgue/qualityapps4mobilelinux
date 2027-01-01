#!/bin/sh
# Puts the calendar that phone/build.sh made on the phone, for its user alone:
#   phone/install.sh [ssh host]            installs or updates
#   phone/install.sh --remove [ssh host]   takes it away, the events stay
set -e
cd "$(dirname "$0")"
remove=
[ "$1" = --remove ] && remove=1 && shift
host=${1:-phone}

program=.local/bin/quality-calendar
entry=.local/share/applications/quality.Calendar.desktop
icons=.local/share/icons/hicolor/scalable/apps
icon=$icons/quality.Calendar.svg
units=.config/systemd/user
# `ssh` starts outside the session that has the user's own systemd.
session='export XDG_RUNTIME_DIR=/run/user/$(id -u)'

# What it was called before it was Quality Calendar, if that is still there.
old="systemctl --user disable --now notboring-calendar-icon.timer 2> /dev/null
    rm -f .local/bin/notboring-calendar .local/share/applications/notboring.Calendar.desktop
    rm -f $icons/notboring.Calendar.svg $icons/notboring.Calendar-*.svg $units/notboring-calendar-icon.*"

if [ "$remove" ]; then
    ssh "$host" "$session; systemctl --user disable --now quality-calendar-icon.timer
        rm -f $program $entry $icon $icons/quality.Calendar-*.svg $units/quality-calendar-icon.*
        $old
        systemctl --user daemon-reload"
    exit
fi

# Each file comes under another name and then takes its place at once, so a
# running calendar and a lost connection do no harm.
put() {
    ssh "$host" "mkdir -p \$(dirname $2) && cat > $2.new && chmod $3 $2.new && mv $2.new $2" < "$1"
}
put out/quality-calendar $program 755
put quality.Calendar.svg $icon 644
# An icon for each day of the month, and the timer that changes them.
COPYFILE_DISABLE=1 tar --no-xattrs -cf - -C icons . |
    ssh "$host" "mkdir -p $icons && tar xmf - --no-same-permissions --no-overwrite-dir -C $icons"
put quality-calendar-icon.service $units/quality-calendar-icon.service 644
put quality-calendar-icon.timer $units/quality-calendar-icon.timer 644
# The launcher need not know ~/.local/bin, so the entry names the whole path.
home=$(ssh "$host" 'echo $HOME' < /dev/null)
sed "s|^Exec=.*|Exec=$home/$program|" quality.Calendar.desktop > out/entry
put out/entry $entry 644
rm out/entry
ssh "$host" "$session; $program --icon && systemctl --user daemon-reload &&
    systemctl --user enable --now quality-calendar-icon.timer && { $old
    systemctl --user daemon-reload; }" < /dev/null
ssh "$host" "ls -l $program && grep Icon= $entry && sha256sum $program" < /dev/null
