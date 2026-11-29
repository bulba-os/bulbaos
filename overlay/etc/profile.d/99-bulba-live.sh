# BulbaOS live session: start the GUI installer on tty1.
if [ -f /etc/bulba/live ] && [ "$(tty 2>/dev/null)" = "/dev/tty1" ] &&
	! grep -q 'bulba.console=1' /proc/cmdline 2>/dev/null; then
	export WLR_RENDERER=pixman
	export WGPU_BACKEND=vulkan
	export XDG_SESSION_TYPE=wayland
	export XDG_RUNTIME_DIR=/run/user/0
	mkdir -p "$XDG_RUNTIME_DIR"
	chmod 700 "$XDG_RUNTIME_DIR"
	if ! pgrep -x seatd >/dev/null 2>&1; then
		seatd -g root >/dev/null 2>&1 &
		sleep 0.3
	fi
	cage -s -- /usr/bin/bulba-installer
	exec bash -i
fi

export PS1='\[\e[1;35m\]bulba:\[\e[0m\]\w# '
