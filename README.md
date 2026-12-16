# Kindle Manager

English · [Español](README.es.md)

Desktop app for 64-bit Windows 11 and Linux that manages a Kindle running KOReader over USB or Wi-Fi. Live screen capture supports the 8th-generation Kindle Basic, including serial code `0K9`.

## Get started

### Linux

Download the CI bundle and install with `sudo apt install ./Kindle*.deb` (Debian/Ubuntu) or run `chmod +x ./Kindle*.AppImage` and open the AppImage (also for Fedora/Arch). For AppImage install curl, util-linux, OpenSSH client and FUSE 2. For CBR install unrar, unrar-free, 7zip with RAR support or bsdtar.

Exit KOReader and mount the Kindle FAT32 volume in your file manager or use **Mount Kindle** (udisks2). Continue at step 2 below. K-Remote needs xdotool on X11 or wtype on Wayland. Compositors without virtual keyboard support require an X11 session. Screen sharing depends on WebKit and desktop permissions.

To build, install Node, Rust and the Ubuntu development packages in `.github/workflows/ci.yml`, then run `npm ci` and `npx tauri build`. Look under `src-tauri/target/release/bundle`.

### Windows and shared setup

1. Download `Kindle-Manager-<version>.exe` from [Releases](https://github.com/kindle-kapps/kindle-manager/releases/latest) and double-click it. No installer needed. The executable is not signed, so Windows SmartScreen may warn you: choose **More info → Run anyway**.
2. To explore the app without connecting a Kindle, choose **Simulator** in the sidebar's mode selector.
3. To pair a Kindle, choose **Device** and open **Connection setup**.
4. Exit KOReader using its own menu and connect a USB data cable. Select **Install key via USB**. Kindle Manager uses the existing ed25519 key in your home directory or creates one and copies the public key to the Kindle.
5. Unplug the cable, open KOReader, and enable **Settings → Network → SSH server**. Make sure the PC and Kindle are on the same Wi-Fi network and select **Test connection**.
6. The app remembers the IP address and checks the Kindle's SSH identity on later connections. If the identity changes after reinstalling KOReader, connect the USB cable and pair it again in connection setup.

Choose **English** or **Español** in the sidebar language selector. The app starts in English by default and uses Spanish on first run if the browser or WebView language starts with `es`.

The app uses the Windows WebView2 runtime. Opening CBR files requires UnRAR or WinRAR. [Tauri prerequisites for Windows](https://v2.tauri.app/start/prerequisites/).

## Try each feature

| Phase | What to try |
| --- | --- |
| 1 · Device | Open **My Kindle** in simulator mode, change its name, and show or hide its serial number. On hardware, connect USB with KOReader closed, or enable SSH and select **Find my Kindle**. The dashboard checks status every ten seconds. |
| 2 · Screen | In **Live screen**, adjust the scale, pause, resume, and save a PNG. Capture on the 0K9 uses grayscale, 600 × 800 pixels, and 608 bytes per row. The app requests a frame every 550 ms when the Kindle and the network respond in time. |
| 3 · Library | Open the library and enter a section from its folder preview. Select a cover to view its details, move the book, or rename it. Add a file or drag it in from your file manager. **Cleanup** collects macOS auxiliary files and Amazon error reports. |
| 4 · Manga | Select a CBZ or an image folder, turn on double-page splitting, and select **Preview**. Save a CBZ on your PC or convert it and send it to the library. The queue processes multiple volumes in parallel. |
| 5 · Settings | In **KOReader settings**, change a reading option, review the summary, and save. Open **Backups** to restore earlier values. On a real Kindle, saving settings restarts KOReader. If SSH is off when it reopens, enable it again. |
| 6 · Tools | In the simulator, create and restore a ZIP, export sample highlights, and open the reading charts. To restore a ZIP on a real Kindle, close KOReader and use USB. To change the Amazon block, connect to the Kindle over SSH. |
| 7 · Executable | Open the downloaded `.exe` and browse the sections with **Simulator** selected. |

The simulator stores its data in the app's local profile. It includes a book with notes, Lua settings, sample files, statistics, and a sample framebuffer. Simulator actions work on that data.

## Hardware and formats

- **USB.** On Windows the app identifies the Kindle FAT32 volume associated with the Amazon USB device. If KOReader is open, exit it and reconnect the cable to make the volume appear.
- **Wi-Fi.** The app connects over SSH as `root` on port 2222 using key authentication. It tries the saved IP address and, when you request a search, looks for that port on the PC's private /24 network. The client opens SSH channels to read or transfer files independently of SFTP.
- **Library.** Each folder appears as a library section with a preview of up to four items. Search filters the current section. Covers can come from KOReader, the first valid page of a CBZ, or the embedded cover in a DRM-free EPUB or MOBI/AZW3. Books without an image display a cover with their title. Store KFX and AZW files are marked as protected. [EPUB cover metadata](https://kb.daisy.org/publishing/docs/epub/cover), [MOBI metadata](https://github.com/kovidgoyal/calibre/blob/master/format_docs/pdb/mobi.txt).
- **Manga.** MOBI files must come from KCC and be DRM-free. Pages are sorted naturally, fitted to 600 × 800 without stretching, and stored as quality-88 JPEGs in an uncompressed CBZ. Double pages are split from right to left. Sending a volume also creates its reading settings in its `.sdr` folder.
- **Backups.** A ZIP includes KOReader settings, statistics, patches, and library reading data. Credentials and protected files are excluded. The ZIP records the files saved on the Kindle. Close KOReader and use USB if you need to include the latest changes still in memory.
- **Amazon block.** When removing an active block, the app saves a copy so it can enable it again. If the block was removed elsewhere before the app saved it, recover the original list from the Kindle before re-enabling it.

## Architecture

`src/` contains the React and TypeScript interface. `src-tauri/src/` contains the asynchronous Rust operations.

- `device.rs` defines `DeviceTransport`, the russh SSH session, and local-volume access for USB and the simulator.
- `status.rs`, `screen.rs`, and `library.rs` handle the dashboard, framebuffer, and files.
- `manga.rs` extracts and prepares pages. `jobs.rs` coordinates background work, progress, and cancellation at safe points.
- `settings.rs` applies changes with KOReader closed. On the Kindle, it uses LuaJIT and KOReader's serializer to preserve other settings. It validates the temporary file before replacing the original. Once sent, the script finishes on the Kindle even if the SSH connection drops.
- `tools.rs` manages backups, statistics, and notes. Changes to `/etc/hosts` go through a function that saves a backup, verifies the result, and attempts to return the system to read-only mode on every script exit. The app never offers to update firmware or reset the Kindle.

[Design notes](docs/design/) are in Spanish.

### Add Kindle models

Extend the codes in `Model::from_serial` in [device.rs](src-tauri/src/device.rs). For recent serial numbers, use the three-character code starting at index 3. Check `G000K9…` with code `0K9` as a reference. Serials that start with `B` or `9` use an older two-character code. If you add screen capture for a different model, verify its resolution, color depth, and stride separately before enabling it. [KOReader model codes](https://github.com/koreader/koreader/blob/master/frontend/device/kindle/device.lua), [KindleTool model table](https://github.com/NiLuJe/KindleTool/blob/master/KindleTool/kindle_tool.h).

### App store for KOReader

**K-Apps → PC connection** uses the paired SSH session. Start K-Dashboard to send system metrics. For screen sharing, select a window in Manager and open **K-Dashboard → PC screen** on the Kindle. Tap the image to leave the viewer. Click **Stop** on the PC to end sharing. This mirrors a source every 3–60 seconds at 600 × 800 in 16 shades of gray. It does not extend the PC desktop. A dropped connection can leave the last frame in `koreader/settings/kapps-screen.png`.

K-Remote starts in test mode. Stop it and uncheck the test option to send fixed shortcuts to the active window. K-Clipboard exchanges up to 32 KiB of text. Use **To PC** on the reader before receiving. Clear exchange files on the Kindle when done. A dot in the sidebar marks active services. You can switch sections while they run.

**App catalog** installs the bundled apps over USB or SSH. **Check GitHub** downloads the public [koreader-apps](https://github.com/kindle-kapps/koreader-apps) catalog for this session and keeps newer bundled versions. Review app details before installation. Uninstall moves the plugin into `koreader/km-removed`. Restart KOReader from its menu after installing, updating or removing apps. **Launcher** sends the selected language, layout, sort and version settings. Close and reopen K-Apps to apply them.

To rebuild the embedded catalog after staging the plugins and their index, run `python scripts/catalog.py PATH_TO_KAPPS`. The output is `src-tauri/resources/catalog.zip`.

### Build and run tests

Development requires Node.js, Rust for Windows with MSVC, and the Visual Studio C++ Build Tools. Run these commands from the project directory.

```powershell
npm ci
npm run build
cargo test --manifest-path src-tauri/Cargo.toml
npm run tauri dev
npm run tauri build -- --no-bundle
```

With the default build configuration, Tauri generates `src-tauri/target/release/kindle-manager.exe`. [Build without an installer with Tauri](https://v2.tauri.app/distribute/).

### Windows verification

Previous Windows testing verified Wi-Fi discovery and 600 × 800 live capture on the Kindle Basic 0K9. Automated tests cover models, the framebuffer, manga, Lua, and simulator workflows for backup, restore, notes, and statistics. Wi-Fi capture rate, USB key installation, KOReader reopening after settings changes, and system changes still need hardware verification. Optional touch control is outside this version.

## Security

The app creates a `kindle_ed25519` key **without a passphrase** that grants `root` access to the Kindle over Wi-Fi. Keep it on your PC and turn off KOReader's SSH server when you are finished using it.

## License

[MIT](LICENSE).
