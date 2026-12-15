-- Soberano Autostart (Wayle + awww/live + Cliphist + Rust HUD)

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

    hl.exec_cmd("dbus-update-activation-environment --systemd --all")
    hl.exec_cmd("systemctl --user reset-failed wayle.service hyprpolkitagent.service awww-daemon.service >/dev/null 2>&1 || true")
    hl.exec_cmd("systemctl --user start hyprpolkitagent.service || /usr/lib/hyprpolkitagent/hyprpolkitagent")
    if not has_live then
        hl.exec_cmd("systemctl --user start awww-daemon.service || awww-daemon")
    end
    hl.exec_cmd("wl-paste --type text --watch cliphist store")
    hl.exec_cmd("wl-paste --type image --watch cliphist store")
    if has_live then
        hl.exec_cmd("systemctl --user restart wayle.service || wayle shell")
    else
        -- Let systemd-owned awww-daemon come up before wayle checks the socket, preventing child zombies
        hl.exec_cmd("bash -c 'for _ in 1 2 3 4 5 6; do awww query >/dev/null 2>&1 && break; sleep 0.05; done; systemctl --user restart wayle.service || wayle shell'")
    end
    hl.exec_cmd(home .. "/dotfiles/scripts/soberano-theme-rs restore-hud")
    hl.exec_cmd("systemctl --user restart soberano-soundd.service || setsid -f " .. home .. "/dotfiles/scripts/soberano-soundd-rs")
    hl.exec_cmd(home .. "/dotfiles/scripts/WallpaperSelect.sh --restore")
    hl.exec_cmd(home .. "/dotfiles/scripts/soberano-cursors-gen-rs --restore --quiet")
    hl.exec_cmd("setsid -f " .. home .. "/dotfiles/scripts/soberano-boot-sound.sh")
    hl.exec_cmd("xhost +SI:localuser:root")
    pcall(require, "config.user_autostart")
end)
