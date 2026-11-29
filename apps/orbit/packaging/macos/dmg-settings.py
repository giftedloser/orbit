# dmgbuild settings for the Orbit disk image (see apps/orbit/scripts/make-dmg.sh).
# dmgbuild writes the Finder layout directly, so no Finder scripting or GUI
# session is needed (works on CI).
app = defines["app"]  # noqa: F821  (injected by dmgbuild)

format = "ULFO"
filesystem = "HFS+"
files = [app]
symlinks = {"Applications": "/Applications"}
icon = "apps/orbit/assets/icon/Orbit.icns"
background = "apps/orbit/packaging/macos/background.tiff"

default_view = "icon-view"
show_status_bar = False
show_tab_view = False
show_toolbar = False
show_pathbar = False
show_sidebar = False
window_rect = ((200, 120), (660, 400))
arrange_by = None
icon_size = 112
text_size = 12
icon_locations = {
    "Orbit.app": (180, 196),
    "Applications": (480, 196),
}
