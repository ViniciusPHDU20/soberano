-- Soberano Autostart (Soberano Bar + awww/live + Cliphist + Rust HUD)

local function file_nonempty(path)
    local f = io.open(path, "r")
    if not f then
        return false
    end
    local content = f:read("*a")
    f:close()
    return content ~= nil and content:match("%S") ~= nil
end

hl.on("hyprland.start", function ()
    local home = os.getenv("HOME") or ""
    local cache = os.getenv("XDG_CACHE_HOME") or (home .. "/.cache")
    local has_live = file_nonempty(cache .. "/soberano_livewallpaper.state")

    local awww_step = ""
    if not has_live then
        awww_step = "systemctl --user restart awww-daemon.service || true; for _ in $(seq 1 30); do [ -n \"$(awww query 2>/dev/null)\" ] && break; sleep 0.05; done; "
    end
    hl.exec_cmd("bash -c 'rt=\"${XDG_RUNTIME_DIR:-/run/user/$(id -u)}/systemd/user\"; for t in hyprland-session.target graphical-session.target; do [ -L \"$rt/$t\" ] && [ \"$(readlink \"$rt/$t\" 2>/dev/null)\" = \"/dev/null\" ] && rm -f \"$rt/$t\"; done; systemctl --user daemon-reload >/dev/null 2>&1 || true; dbus-update-activation-environment --systemd --all; systemctl --user stop hyprpolkitagent.service >/dev/null 2>&1 || true; systemctl --user stop wayle.service >/dev/null 2>&1 || true; pkill -f \"[h]yprpolkitagent\" >/dev/null 2>&1 || true; systemctl --user reset-failed soberano-bar.service >/dev/null 2>&1 || true; systemctl --user reset-failed soberano-polkit.service >/dev/null 2>&1 || true; systemctl --user reset-failed awww-daemon.service >/dev/null 2>&1 || true; systemctl --user restart soberano-polkit.service || setsid -f " .. home .. "/dotfiles/scripts/soberano-polkitd; " .. awww_step .. "systemctl --user restart soberano-bar.service || setsid -f " .. home .. "/dotfiles/scripts/soberano-bar-rs'")
    hl.exec_cmd("wl-paste --type text --watch cliphist store")
    hl.exec_cmd("wl-paste --type image --watch cliphist store")
    hl.exec_cmd(home .. "/dotfiles/scripts/soberano-theme-rs restore-hud")
    hl.exec_cmd("systemctl --user restart soberano-soundd.service || setsid -f " .. home .. "/dotfiles/scripts/soberano-soundd-rs")
    hl.exec_cmd(home .. "/dotfiles/scripts/WallpaperSelect.sh --restore")
    hl.exec_cmd(home .. "/dotfiles/scripts/soberano-cursors-gen-rs --restore --quiet")
    hl.exec_cmd("setsid -f " .. home .. "/dotfiles/scripts/soberano-boot-sound.sh")
    hl.exec_cmd("xhost +SI:localuser:root")
    hl.exec_cmd("setsid -f " .. home .. "/dotfiles/scripts/soberano-welcome-rs --autostart")
    pcall(require, "config.user_autostart")
end)
