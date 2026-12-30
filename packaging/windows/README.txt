scrapsUI 0.4 / Windows x64

Extract this folder to a writable location. Open scraps_ui_gallery.exe.
Click the scrapsUI logo or press Ctrl+7 to open Workbench. Press F12 for
the inspector. Keep scraps_ui.exe beside the gallery executable.

From PowerShell in the extracted directory, you can also run

    .\scraps_ui_gallery.exe --workbench --layout .\layout.json
    .\scraps_ui_gallery.exe --windows
    .\scraps_ui_gallery.exe --page editor
    .\scraps_ui_gallery.exe --workbench --panel design --light

In Workbench, double-click Records to open a second native window.
Edit a monthly reading to update the chart. Choose Dock to return the
grid to its group. The layout file keeps panel order and window bounds.
The sample data resets on launch.

The default renderer needs a working Direct3D 12 adapter. This local
build is unsigned. It includes the desktop services and PDF features.
No installer, Rust toolchain or browser runtime is required.
For the Rust and C/C++ APIs use the separate source and host archives.
License texts and dependency notices are in licenses.
