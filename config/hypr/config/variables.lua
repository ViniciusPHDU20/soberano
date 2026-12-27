-- Soberano Default Apps & Hardware Variables

local _scripts = (os.getenv("HOME") or "") .. "/dotfiles/scripts"

TERMINAL     = "kitty"
FILE_MANAGER = _scripts .. "/soberano-files-rs"
BROWSER      = "firefox"
EDITOR       = "gnome-text-editor --new-window"
CALCULATOR   = _scripts .. "/soberano-launcher-rs --calc"
LAUNCHER     = _scripts .. "/soberano-launcher-rs"

-- Monitors (empty = auto-detect active monitor; override in user_variables.lua if needed)
MONITOR1 = ""
MONITOR2 = ""
MONITOR3 = ""
PRIMARY_MONITOR = MONITOR1

-- Workspaces
NUM_WPM = 10
