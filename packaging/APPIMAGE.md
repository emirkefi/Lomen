# Packaging & AppImage Notes

## Architecture Split in Packaging
OmenDeck strictly separates privileges:
- **`omend`** (root systemd service) must be installed natively via your distro package (`PKGBUILD`, `.deb`, `.rpm`) or `install.sh` so `systemd` manages `/run/omend/omend.sock` with group `omend` (`0660`).
- **`omendeck`** (unprivileged GUI) can be distributed as a native binary, `.deb`, `.rpm`, or **AppImage**.

## Building an AppImage for the GUI
From `gui/`:
```bash
npm ci
npm run tauri build -- --bundles appimage
```
The resulting `.AppImage` connects to `/run/omend/omend.sock` (or `$OMEND_SOCKET` for mock/dev mode). Never run the AppImage with `sudo`.

## Post-Install Steps (Live Hardware Mode)
```bash
sudo systemd-sysusers
sudo usermod -aG omend "$USER"
sudo systemctl enable --now omend.service
# Re-login so the `omend` group membership takes effect
```
