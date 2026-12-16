-- Input Configuration (Auto-detected Keyboard Layout + Zero-Accel Low-Latency Input)

hl.config({
    input = {
        kb_layout = KB_LAYOUT or "us",
        accel_profile = "flat",
        sensitivity = 0.0,
        repeat_delay = 220,
        repeat_rate = 45,
    },
})

hl.gesture({ fingers = 4, direction = "horizontal", action = "workspace" })
hl.gesture({ fingers = 3, direction = "down",       action = "close" })
hl.gesture({ fingers = 3, direction = "up",         action = "fullscreen" })
hl.gesture({ fingers = 3, direction = "left",       action = "float" })
