#!/bin/sh
# Puts the calendar that phone/build.sh made on the phone, for its user alone:
#   phone/install.sh [ssh host]            installs or updates
#   phone/install.sh --remove [ssh host]   takes it away, the events stay
set -e
cd "$(dirname "$0")"
remove=
[ "$1" = --remove ] && remove=1 && shift
host=${1:-phone}

program=.local/bin/notboring-calendar
entry=.local/share/applications/notboring.Calendar.desktop
icon=.local/share/icons/hicolor/scalable/apps/notboring.Calendar.svg

if [ "$remove" ]; then
    ssh "$host" "rm -f $program $entry $icon"
    exit
fi

# Each file comes under another name and then takes its place at once, so a
# running calendar and a lost connection do no harm.
put() {
    ssh "$host" "mkdir -p \$(dirname $2) && cat > $2.new && chmod $3 $2.new && mv $2.new $2" < "$1"
}
put out/notboring-calendar $program 755
put notboring.Calendar.svg $icon 644
# The launcher need not know ~/.local/bin, so the entry names the whole path.
home=$(ssh "$host" 'echo $HOME' < /dev/null)
sed "s|^Exec=.*|Exec=$home/$program|" notboring.Calendar.desktop > out/entry
put out/entry $entry 644
rm out/entry
ssh "$host" "ls -l $program $entry $icon && sha256sum $program" < /dev/null
