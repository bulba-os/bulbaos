# Keep GTK applications, icons and cursors coherent with the BulbaOS theme.
if [ -r /etc/bulba/theme ] && [ "$(cat /etc/bulba/theme 2>/dev/null)" = "dark" ]; then
	export GTK_THEME="Adwaita:dark"
else
	export GTK_THEME="Adwaita"
fi
export XCURSOR_THEME=Adwaita
export XCURSOR_SIZE=24
export GDK_BACKEND=wayland
