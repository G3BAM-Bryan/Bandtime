# BandTime

Desktop companion for WSJT-X. It listens on the UDP reporting port, lists decoded FT8 (and FT4) messages, and averages the **DT** column — the same time-error figure highlighted in the WSJT-X band-activity window.

A positive DT means the signal arrived late, so this computer’s clock is ahead of that station. BandTime can step the clock by the opposite of a selected message, or by the opposite of the band average. The idea is the same one described at [kk5jy.net/tweaktime](https://kk5jy.net/tweaktime/): line the local clock up with the stations you are actually decoding, which is what the WSJT-X decoder wants.

## Install on Debian (Plasma menu)

```sh
sudo apt install ./bandtime_*_amd64.deb
```

Or open the `.deb` in Discover. The package depends only on the C library, so Discover does not have to pull a pile of extra packages in the same step. After installation, **BandTime** by G3BAM is in the application menu under Utilities. The icon is the green tower.

The package installs:

- `/usr/bin/bandtime` — the window
- `/usr/bin/bandtime-setclock` — the small helper that turns NTP off and steps the clock
- a desktop entry and hicolor icons, including the title-bar icon
- a polkit rule so the person logged in at the keyboard can step the clock with no password

Removing it: `sudo apt remove bandtime`.

Build the package from source (Rust 1.88 or newer):

```sh
cargo build --release
sh packaging/build-deb.sh
```

## Windows

Download `bandtime-windows-x64.zip` from the [GitHub releases](https://github.com/G3BAM-Bryan/Bandtime/releases). Unzip it. Keep `bandtime.exe` and `bandtime-setclock.exe` in the same folder, and start `bandtime.exe`.

The first launch may show Windows SmartScreen. Choose **More info**, then **Run anyway**. When BandTime steps the clock, approve the administrator prompt.

## Mac

Download the zip that matches the Mac from the same releases page: `bandtime-macos-apple.zip` for Apple silicon, `bandtime-macos-intel.zip` for Intel. Unzip it. Keep `bandtime` and `bandtime-setclock` in the same folder.

The app is not notarized. The first time, right-click `bandtime`, choose **Open**, then **Open** again. macOS asks for an administrator password when the clock changes.

Settings still uses a time-zone name such as `Europe/London` or `America/New_York`. On Windows the common names in that list are translated; other names are left as they are on Linux and Mac.

## Point WS at it

1. WS or WSJT-X → **Settings → Reporting**
2. UDP Server: `127.0.0.1` (this computer)
3. UDP Server port number: the port shown in BandTime (default **2237**)
4. Leave **Accept UDP requests** checked
5. In BandTime, **Listen address** is where it waits. `127.0.0.1` is this computer. `0.0.0.0` means every address on this computer. Press **Listen** after changing it.

WS can send to only one address. That is why two programs both set to `127.0.0.1` port `2237` do not both hear the band — and why a multicast group such as `239.255.0.1` is ignored by QSO Director and most loggers.

## Several programs at once

Turn on **Share WS messages with other programs**. Add a row for each other program. Each one needs its own port.

Example: BandTime listens on **2237**. QSO Director listens on **2238**.

1. WS → Reporting → UDP Server `127.0.0.1`, port **2237**.
2. BandTime → add **QSO Director**, address `127.0.0.1`, its port **2238**.
3. QSO Director → listen on `127.0.0.1` port **2238**, not 2237.

BandTime keeps the decodes for the clock, repeats every message to each program in the list, and sends their answers back to WS. Logging, setting the next call, and halt-transmit still reach WS. BandTime still answers WS itself, so stepping the clock is unchanged: the step moves this computer’s clock, which is the clock WS uses.

Add as many programs as you need (up to 32). Do not put 2237 in the list — that port belongs to BandTime. Leave **Multicast group** blank unless you already have a working multicast setup, then press **Listen**.

## What the average means

The large number is the mean DT of recent decodes.

- Each station contributes at most a few samples, so one loud local station cannot dominate.
- Samples older than the window (default 8 minutes) drop out.
- With **Trim outliers** on, a median/MAD filter sets aside decodes that are wildly off (often a false decode, not your clock).
- **Apply average** steps the clock by `−average × strength`. 100% aims straight at zero. A lower strength eases the clock instead of jumping it.
- **Sync clock to …** uses that one row’s DT at full strength, ignoring the average.

Steps larger than 2 seconds from the band average are refused. **Apply average** turns automatic time off and steps the clock in one click. There is no extra confirmation and no password while you are logged in at the machine.

While BandTime is open it can set the clock from an atomic time server when the window opens, and turn the computer’s automatic time back on when the window closes. Both are on by default, and either can be switched off in Settings. **Set clock from atomic time** does that correction immediately. Settings also chooses the time zone and whether the gauge should hold the average inside ±100 ms (the default) or ±50 ms.

The gauge is an analog meter from −200 ms to +200 ms. Zero is straight up. The scale is black inside the band you chose and red outside it. The numbers sit above the scale. Both ±100 ms (the default) and ±50 ms are listed in Settings, and the red zone moves as soon as you pick one. The meter follows the width of the window, so it can be narrowed into a single column. Settings also has colour schemes: the desktop default, BandTime, a light scheme meant to sit beside WSJT-X, and a few others.

On a Wayland Plasma session the window opens through XWayland (`xwayland` package), which Debian KDE installs by default.
