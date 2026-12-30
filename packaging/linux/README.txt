scrapsUI / Linux gallery and developer tools

Run ./AppRun in a graphical session. No system installation is needed.
Use Ctrl+1 through Ctrl+6 to switch pages, F11 for layout bounds and
F12 to open the inspector. The command-line tool is ./usr/bin/scraps_ui.

Run ./AppRun --windows to open poster settings and a live preview.
Ctrl+N opens an independent gallery. Ctrl+W closes the focused window.
In the editor (Ctrl+5), drag a tab out or press Ctrl+Shift+D to detach.
Choose Dock to return it. The editor uses in-memory examples.

Click the logo or press Ctrl+7 to open Workbench from the gallery.
Run ./AppRun --workbench --layout "$HOME/field-layout.json" to explore
nine panels. Drag a tab to a panel edge to split it. Double-click a tab
to detach it. Closing the main window saves the arrangement. Select
Tools to try the desktop actions. These use the session D-Bus, tray
host and file portal. Install Zenity for message dialogs. The PDF and
desktop features are enabled. Run ./AppRun --workbench --help for flags.

On Arch Linux or Omarchy, from a terminal inside your Hyprland session,
you can explicitly request the Wayland and Vulkan backends.

    SCRAPS_UI_WINDOW_BACKEND=wayland WGPU_BACKEND=vulkan SCRAPS_UI_BENCH=1 ./AppRun

A Vulkan driver must be installed for your GPU. Check vulkaninfo --summary
if no adapter is found. The normal launcher uses automatic selection.
The optional X11 backend requires a running X server and X11 libraries.

This archive contains the example application. For Rust application
development use the source workspace and cargo add --path ../scraps_ui.
See docs/arch.md there for the complete tested setup and limitations.
License and dependency notices are in usr/share/licenses/scraps_ui_gallery_bin.

