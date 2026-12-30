-- ==============================================================================
-- Soberano Keybindings (Hyprland Lua + Wayle + Matugen + Fuzzel)
-- ==============================================================================

local mainMod = "SUPER"
local launchPrefix = ""
local scriptsDir = os.getenv("HOME") .. "/dotfiles/scripts"

local function digitCode(d)
    return "code:" .. (d == 0 and 19 or (9 + d))
end

---------------------------
---- WINDOW MANAGEMENT ----
---------------------------

hl.bind(mainMod .. " + Escape",      hl.dsp.exec_cmd("hyprctl kill"))
hl.bind(mainMod .. " + Q",           hl.dsp.window.close())
hl.bind(mainMod .. " + SHIFT + Q",   hl.dsp.exec_cmd(scriptsDir .. "/KillActiveProcess.sh"))
hl.bind(mainMod .. " + Space",       hl.dsp.window.float({ action = "toggle" }))
hl.bind(mainMod .. " + ALT + Space", hl.dsp.window.float({ action = "toggle" }))
hl.bind(mainMod .. " + F",           hl.dsp.window.fullscreen())
hl.bind(mainMod .. " + SHIFT + F",   hl.dsp.window.fullscreen({ mode = 1 }))
hl.bind(mainMod .. " + J",           hl.dsp.layout("togglesplit"))

-- Change focus
hl.bind(mainMod .. " + Left",  hl.dsp.focus({ direction = "left" }))
hl.bind(mainMod .. " + Right", hl.dsp.focus({ direction = "right" }))
hl.bind(mainMod .. " + Up",    hl.dsp.focus({ direction = "up" }))
hl.bind(mainMod .. " + Down",  hl.dsp.focus({ direction = "down" }))
-- Cycle only through workspaces that have open apps, wrapping back to the first
local function cycleOccupiedWorkspace(step)
    local aw = hl.get_active_workspace()
    local cur = aw and aw.id or 1
    local occupied = {}
    for _, w in ipairs(hl.get_workspaces()) do
        if w.id > 0 then
            local wins = hl.get_workspace_windows(w.id)
            if wins and #wins > 0 then
                table.insert(occupied, w.id)
            end
        end
    end
    table.sort(occupied)
    if #occupied == 0 then return end
    if step > 0 then
        for _, id in ipairs(occupied) do
            if id > cur then
                hl.dispatch(hl.dsp.focus({ workspace = id }))
                return
            end
        end
        hl.dispatch(hl.dsp.focus({ workspace = occupied[1] }))
    else
        for i = #occupied, 1, -1 do
            if occupied[i] < cur then
                hl.dispatch(hl.dsp.focus({ workspace = occupied[i] }))
                return
            end
        end
        hl.dispatch(hl.dsp.focus({ workspace = occupied[#occupied] }))
    end
end

-- Cycle through all open windows (ordered by workspace and address), wrapping back to the first window
local function cycleAllWindows(step)
    local all = hl.get_windows()
    if not all then return end
    local wins = {}
    for _, w in ipairs(all) do
        if w.workspace and w.workspace.id > 0 then
            table.insert(wins, w)
        end
    end
    if #wins < 2 then return end
    table.sort(wins, function(a, b)
        if a.workspace.id ~= b.workspace.id then
            return a.workspace.id < b.workspace.id
        end
        return tostring(a.address) < tostring(b.address)
    end)
    local active = hl.get_active_window()
    local cur_addr = active and tostring(active.address) or ""
    local idx = 1
    for i, w in ipairs(wins) do
        if tostring(w.address) == cur_addr then
            idx = i
            break
        end
    end
    local next_idx = ((idx - 1 + step) % #wins) + 1
    hl.dispatch(hl.dsp.focus({ window = wins[next_idx] }))
end

hl.bind("ALT + Tab",                 hl.dsp.exec_cmd(scriptsDir .. "/soberano-overview-rs --switcher"))
hl.bind("ALT + SHIFT + Tab",         hl.dsp.exec_cmd(scriptsDir .. "/soberano-overview-rs --switcher-prev"))
hl.bind(mainMod .. " + Tab",         function() cycleOccupiedWorkspace(1) end)
hl.bind(mainMod .. " + SHIFT + Tab", function() cycleOccupiedWorkspace(-1) end)

-- Move active window
hl.bind(mainMod .. " + SHIFT + Up",                   hl.dsp.window.move({ direction = "u" }))
hl.bind(mainMod .. " + SHIFT + Right",                hl.dsp.window.move({ direction = "r" }))
hl.bind(mainMod .. " + SHIFT + Left",                 hl.dsp.window.move({ direction = "l" }))
hl.bind(mainMod .. " + SHIFT + Down",                 hl.dsp.window.move({ direction = "d" }))
hl.bind(mainMod .. " + SHIFT + mouse_up",             hl.dsp.window.move({ monitor   = "-1" }))
hl.bind(mainMod .. " + SHIFT + mouse_down",           hl.dsp.window.move({ monitor   = "+1" }))
hl.bind(mainMod .. " + CONTROL + SHIFT + Right",      hl.dsp.window.move({ workspace = "m+1" }))
hl.bind(mainMod .. " + CONTROL + SHIFT + Left",       hl.dsp.window.move({ workspace = "m-1" }))
hl.bind(mainMod .. " + CONTROL + SHIFT + mouse_up",   hl.dsp.window.move({ workspace = "m-1" }))
hl.bind(mainMod .. " + CONTROL + SHIFT + mouse_down", hl.dsp.window.move({ workspace = "m+1" }))

-- Move active window to workspace 1..10
for i = 1, NUM_WPM do
    local key = i % 10
    hl.bind(mainMod .. " + SHIFT + " .. digitCode(key), hl.dsp.window.move({ workspace = i }))
    hl.bind(mainMod .. " + SHIFT + ALT + " .. digitCode(key), hl.dsp.window.move({ workspace = i, follow = false }))
end

-- Move & Resize with mouse
hl.bind(mainMod .. " + mouse:272", hl.dsp.window.drag())
hl.bind(mainMod .. " + mouse:273", hl.dsp.window.resize())

-- Zoom
local function zoomfunction(value)
    local zoomvalue = hl.get_config("cursor:zoom_factor")
    if (zoomvalue + value) > 3.0 then
        hl.config({ cursor = { zoom_factor = 3.0 } })
    elseif (zoomvalue + value) < 1.0 then
        hl.config({ cursor = { zoom_factor = 1.0 } })
    else
        hl.config({ cursor = { zoom_factor = zoomvalue + value } })
    end
end
hl.bind(mainMod .. " + Minus",   function() zoomfunction(-0.3) end, { repeating = true })
hl.bind(mainMod .. " + Plus",    function() zoomfunction(0.3) end,  { repeating = true })
hl.bind(mainMod .. " + code:82", function() zoomfunction(-0.3) end, { repeating = true })
hl.bind(mainMod .. " + code:86", function() zoomfunction(0.3) end,  { repeating = true })

-----------------------------
---- LAUNCHER & APPS --------
-----------------------------

hl.bind(mainMod .. " + Return",        hl.dsp.exec_cmd(launchPrefix .. TERMINAL))
hl.bind("SUPER + SUPER_L",             hl.dsp.exec_cmd(scriptsDir .. "/soberano-dashboard-rs"), { release = true })
hl.bind(mainMod .. " + D",             hl.dsp.exec_cmd(LAUNCHER))
hl.bind(mainMod .. " + E",             hl.dsp.exec_cmd(launchPrefix .. FILE_MANAGER))
hl.bind(mainMod .. " + B",             hl.dsp.exec_cmd(launchPrefix .. BROWSER))
hl.bind(mainMod .. " + T",             hl.dsp.exec_cmd(launchPrefix .. EDITOR))
hl.bind(mainMod .. " + C",             hl.dsp.exec_cmd(launchPrefix .. CALCULATOR))
hl.bind("XF86Calculator",              hl.dsp.exec_cmd(launchPrefix .. CALCULATOR))
hl.bind("CONTROL + SHIFT + Escape",    hl.dsp.exec_cmd(launchPrefix .. TERMINAL .. " -e btop"))

-- GLSL Screen Shaders Post-Processing (direct native Rust engine, zero bash wrapper)
hl.bind(mainMod .. " + ALT + S",        hl.dsp.exec_cmd(scriptsDir .. "/soberano-theme-rs shader menu"))
hl.bind(mainMod .. " + ALT + N",        hl.dsp.exec_cmd(scriptsDir .. "/soberano-theme-rs shader toggle-night"))
hl.bind(mainMod .. " + ALT + V",        hl.dsp.exec_cmd(scriptsDir .. "/soberano-theme-rs shader toggle-vibrance"))

-- Session & Lock (soberano-lock-rs toca o som DSP do próprio tema de bloqueio; fallback mantém soberano-sound.sh)
local lockCmd = "([ -x " .. scriptsDir .. "/soberano-lock-rs ] && (pidof soberano-lock-rs || " .. scriptsDir .. "/soberano-lock-rs)) || (" .. scriptsDir .. "/soberano-sound.sh lock; command -v hyprlock >/dev/null && (pidof hyprlock || hyprlock)) || loginctl lock-session"
hl.bind(mainMod .. " + L",             hl.dsp.exec_cmd(lockCmd))
hl.bind("CONTROL + ALT + L",           hl.dsp.exec_cmd(lockCmd))
hl.bind(mainMod .. " + X",             hl.dsp.exec_cmd(scriptsDir .. "/soberano-session-rs"))
hl.bind("CONTROL + ALT + Delete",      hl.dsp.exec_cmd(scriptsDir .. "/soberano-session-rs"))

---------------------------
---- HARDWARE CONTROLS ----
---------------------------

hl.bind("XF86AudioRaiseVolume",  hl.dsp.exec_cmd("wpctl set-volume -l 1.5 @DEFAULT_AUDIO_SINK@ 5%+; v=$(wpctl get-volume @DEFAULT_AUDIO_SINK@ | awk '{printf \"%d %d\", $2*100+0.5, ($3==\"[MUTED]\"?1:0)}'); " .. scriptsDir .. "/soberano-bar-rs osd volume $v >/dev/null 2>&1; " .. scriptsDir .. "/soberano-sound.sh volume"), { locked = true, repeating = true })
hl.bind("XF86AudioLowerVolume",  hl.dsp.exec_cmd("wpctl set-volume @DEFAULT_AUDIO_SINK@ 5%-; v=$(wpctl get-volume @DEFAULT_AUDIO_SINK@ | awk '{printf \"%d %d\", $2*100+0.5, ($3==\"[MUTED]\"?1:0)}'); " .. scriptsDir .. "/soberano-bar-rs osd volume $v >/dev/null 2>&1; " .. scriptsDir .. "/soberano-sound.sh volume"),        { locked = true, repeating = true })
hl.bind("XF86AudioMute",         hl.dsp.exec_cmd("wpctl set-mute @DEFAULT_AUDIO_SINK@ toggle; v=$(wpctl get-volume @DEFAULT_AUDIO_SINK@ | awk '{printf \"%d %d\", $2*100+0.5, ($3==\"[MUTED]\"?1:0)}'); " .. scriptsDir .. "/soberano-bar-rs osd volume $v >/dev/null 2>&1; " .. scriptsDir .. "/soberano-sound.sh mute"),           { locked = true })
hl.bind("XF86AudioMicMute",      hl.dsp.exec_cmd("wpctl set-mute @DEFAULT_AUDIO_SOURCE@ toggle; v=$(wpctl get-volume @DEFAULT_AUDIO_SOURCE@ | awk '{printf \"%d %d\", $2*100+0.5, ($3==\"[MUTED]\"?1:0)}'); " .. scriptsDir .. "/soberano-bar-rs osd mic $v >/dev/null 2>&1"),     { locked = true })
hl.bind(mainMod .. " + ALT + M",       hl.dsp.exec_cmd(scriptsDir .. "/soberano-sound-menu.sh"))
hl.bind(mainMod .. " + ALT + O",       hl.dsp.exec_cmd(scriptsDir .. "/soberano-audiod-rs gui"))
hl.bind(mainMod .. " + ALT + U",       hl.dsp.exec_cmd(scriptsDir .. "/soberano-sysup-rs"))

hl.bind("XF86AudioPlay",         hl.dsp.exec_cmd("playerctl play-pause"), { locked = true })
hl.bind("XF86AudioPause",        hl.dsp.exec_cmd("playerctl play-pause"), { locked = true })
hl.bind("XF86AudioNext",         hl.dsp.exec_cmd("playerctl next"),       { locked = true })
hl.bind("XF86AudioPrev",         hl.dsp.exec_cmd("playerctl previous"),   { locked = true })

hl.bind("XF86MonBrightnessUp",   hl.dsp.exec_cmd("brightnessctl set 5%+; p=$(brightnessctl -m | cut -d, -f4 | tr -d '%'); " .. scriptsDir .. "/soberano-bar-rs osd brightness ${p:-50} >/dev/null 2>&1"), { locked = true, repeating = true })
hl.bind("XF86MonBrightnessDown", hl.dsp.exec_cmd("brightnessctl set 5%-; p=$(brightnessctl -m | cut -d, -f4 | tr -d '%'); " .. scriptsDir .. "/soberano-bar-rs osd brightness ${p:-50} >/dev/null 2>&1"), { locked = true, repeating = true })

-----------------------------------
---- SOBERANO ENGINE & THEMING ----
-----------------------------------

-- Screen Capture & Color Picker (Native Rust Wayland: soberano-shot-rs)
hl.bind(mainMod .. " + P",           hl.dsp.exec_cmd(scriptsDir .. "/soberano-shot-rs --pick"))
hl.bind("Print",                     hl.dsp.exec_cmd(scriptsDir .. "/soberano-shot-rs --area"))
hl.bind(mainMod .. " + Print",       hl.dsp.exec_cmd(scriptsDir .. "/soberano-shot-rs --full"))
hl.bind(mainMod .. " + SHIFT + Print", hl.dsp.exec_cmd(scriptsDir .. "/soberano-shot-rs --copy"))

-- 60% Keyboard friendly shortcuts (No Print key required)
hl.bind(mainMod .. " + SHIFT + S",   hl.dsp.exec_cmd(scriptsDir .. "/soberano-shot-rs --area"))

-- Wallpaper + Matugen Dynamic Material You (direct native Rust binaries)
hl.bind(mainMod .. " + W",           hl.dsp.exec_cmd(scriptsDir .. "/wallpaper-picker-rs"))
hl.bind(mainMod .. " + SHIFT + W",   hl.dsp.exec_cmd(scriptsDir .. "/soberano-livewallpaper.sh"))
hl.bind(mainMod .. " + CONTROL + W", hl.dsp.exec_cmd(scriptsDir .. "/soberano-livewallpaper.sh"))
hl.bind(mainMod .. " + ALT + W",     hl.dsp.exec_cmd(scriptsDir .. "/wallpaper-picker-rs --random"))
hl.bind(mainMod .. " + ALT + B",     hl.dsp.exec_cmd(scriptsDir .. "/soberano-theme-rs scheme"))
hl.bind(mainMod .. " + CONTROL + B", hl.dsp.exec_cmd(scriptsDir .. "/soberano-theme-rs"))
hl.bind(mainMod .. " + ALT + A",     hl.dsp.exec_cmd(scriptsDir .. "/soberano-theme-rs animations"))

-- Display & Monitor Manager (Resolution & Refresh Rate - Native Rust GTK4)
hl.bind(mainMod .. " + M",           hl.dsp.exec_cmd(scriptsDir .. "/display-picker-rs"))
hl.bind(mainMod .. " + SHIFT + M",   hl.dsp.exec_cmd(scriptsDir .. "/display-picker-rs"))

-- Game Mode (CPU Performance + GPU Clocks Low-Latency Mode)
hl.bind(mainMod .. " + SHIFT + G",   hl.dsp.exec_cmd(scriptsDir .. "/GameMode.sh"))
hl.bind(mainMod .. " + G",           hl.dsp.exec_cmd(scriptsDir .. "/GameMode.sh"))
hl.bind(mainMod .. " + F1",          hl.dsp.exec_cmd(scriptsDir .. "/GameMode.sh"))
hl.bind(mainMod .. " + SHIFT + B",   hl.dsp.exec_cmd(scriptsDir .. "/soberano-bigpicture-rs"))

-- Power & Performance Profiles (Eco 0.61GHz / Balanced / Compute / Game)
hl.bind(mainMod .. " + F2",          hl.dsp.exec_cmd(scriptsDir .. "/soberano-power-profile.sh --menu"))
hl.bind(mainMod .. " + SHIFT + P",   hl.dsp.exec_cmd(scriptsDir .. "/soberano-power-profile.sh --menu"))
hl.bind(mainMod .. " + SHIFT + E",   hl.dsp.exec_cmd(scriptsDir .. "/soberano-power-profile.sh --toggle-eco"))

-- Visual Clipboard History (soberano-launcher-rs --clipboard + cliphist)
hl.bind(mainMod .. " + V",           hl.dsp.exec_cmd(scriptsDir .. "/soberano-launcher-rs --clipboard"))

-- Refresh Soberano Shell Bar (instant live reload, fallback systemd restart)
hl.bind(mainMod .. " + ALT + R",     hl.dsp.exec_cmd(scriptsDir .. "/soberano-bar-rs reload || systemctl --user restart soberano-bar.service"))

-- Workspace Overview (nativo, GTK4)
hl.bind(mainMod .. " + A",           hl.dsp.exec_cmd(scriptsDir .. "/soberano-overview.sh"))

-- Keybindings Visual HUD (direct native Rust binary)
hl.bind(mainMod .. " + SHIFT + K",   hl.dsp.exec_cmd(scriptsDir .. "/soberano-keybinds-rs"))
hl.bind(mainMod .. " + K",           hl.dsp.exec_cmd(scriptsDir .. "/soberano-keybinds-rs"))
hl.bind(mainMod .. " + H",           hl.dsp.exec_cmd(scriptsDir .. "/soberano-keybinds-rs"))
hl.bind(mainMod .. " + question",    hl.dsp.exec_cmd(scriptsDir .. "/soberano-keybinds-rs"))
hl.bind(mainMod .. " + SHIFT + slash", hl.dsp.exec_cmd(scriptsDir .. "/soberano-keybinds-rs"))

-------------------------------
---- WORKSPACES & MONITORS ----
-------------------------------

for i = 1, NUM_WPM do
    local key = i % 10
    hl.bind(mainMod .. " + " .. digitCode(key), hl.dsp.focus({ workspace = i }))
end

hl.bind(mainMod .. " + CONTROL + Right",       hl.dsp.focus({ workspace = "m+1" }))
hl.bind(mainMod .. " + CONTROL + Left",        hl.dsp.focus({ workspace = "m-1" }))
hl.bind(mainMod .. " + CONTROL + Down",        hl.dsp.focus({ workspace = "emptym" }))

hl.bind(mainMod .. " + mouse_down",           hl.dsp.focus({ workspace = "m-1" }))
hl.bind(mainMod .. " + mouse_up",             hl.dsp.focus({ workspace = "m+1" }))
hl.bind(mainMod .. " + CONTROL + mouse_up",   hl.dsp.focus({ workspace = "m-1" }))
hl.bind(mainMod .. " + CONTROL + mouse_down", hl.dsp.focus({ workspace = "m+1" }))

hl.bind(mainMod .. " + CONTROL + S", hl.dsp.window.move({ workspace = "special" }))
hl.bind(mainMod .. " + S",           hl.dsp.workspace.toggle_special())
