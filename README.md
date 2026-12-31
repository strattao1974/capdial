# <img src="assets/capdial.png" width="36" alt=""> CapDial

CapDial turns a 3Dconnexion SpaceMouse into a volume dial for Windows. Twist the cap to change the volume. Press it down to mute, or press it twice to switch between your headset and speakers. Tilt it left or right for the previous or next track. You can change what each of these does, and use the two side buttons too.

![The pop-up showing the volume, muted, and a switch to the headset](docs/dial.png)

- **It leaves your 3D work alone.** While Fusion, SolidWorks, Blender or another program on your list is in front, CapDial does nothing. After you leave it, nothing counts until you've let go of the cap.
- **A small twist is slow and a big one is fast**, so you can nudge the volume or sweep it.
- **A resting hand does nothing.** Only a firm press or a clear tilt counts, and a push in the middle of a twist is ignored.
- **You see the volume of the output you switch to**, before anything plays too loud.
- **It skips through YouTube:** with a video in front in your browser, tilt left or right to go back or forward 5 seconds, and keep it tilted to go on. Tilt forward or back for the next or previous chapter.
- **It works alongside 3Dconnexion's own driver** and doesn't change its settings.
- **It's small:** one file of under 1 MB, using about 10 MB of memory. It never goes online.

## Install

1. Download `CapDial.zip` from the [latest release](../../releases/latest) and unzip it into a folder you'll keep.
2. Run `capdial.exe`. Windows may warn that it comes from an unknown publisher, because the program isn't signed. Click **More info**, then **Run anyway**.
3. In the Settings window that opens, tick the outputs you want to switch between and click **Save**.

CapDial then sits in the tray. Click its icon for **Pause**, **Settings…** and **Quit**.

If you move `capdial.exe` later, run it once from its new place and **Start with Windows** follows it.

To remove it, untick **Start with Windows** in Settings, quit CapDial, and delete its folder and `%APPDATA%\CapDial`.

## Settings

![The General tab of the Settings window](docs/settings.png)

- **Outputs:** **Next output** goes to the next ticked one and skips any that aren't connected. **Shown as** is the name on the pop-up.
- **Volume speed and dial size.**
- **Output at login:** start the PC on the same output every time. Needs **Start with Windows**.
- **Programs to ignore:** open the program first, then choose it from the list and click **Add**.

![The Controls tab of the Settings window](docs/controls.png)

- **Press, double press, hold down and the two side buttons:** each can mute, go to the next output or to a particular one, play or pause, change track, open Settings, or do nothing.
- **Tilt left / right and back / forward:** the previous or next track or output, or nothing.
- **YouTube:** untick it if tilting should do the same there as everywhere else.
- **Press firmness, and the times for a double press and for holding down.** A press that mutes does so at once. Anything else, such as play / pause, waits until it can't become a double press. Set **Double press** to **Nothing** and a press never waits.

3Dconnexion's driver has its own actions for the side buttons. If you use them here, turn those off in 3Dconnexion Settings.

The settings are kept in `%APPDATA%\CapDial\settings.json`. If that file gets damaged, CapDial tells you, keeps a copy as `settings.damaged.json` and opens Settings so you can choose again.

## What it works with

- Windows 11, 64-bit.
- Made and tested with a **SpaceMouse Compact**. Other SpaceMouse models should work, but haven't been tried. If yours does or doesn't, please [open an issue](../../issues).

## If something else moves too

3Dconnexion's driver may also scroll or zoom the program in front when you twist, press or tilt the cap. If it does, turn that movement off for that program in 3Dconnexion Settings.

## Building

You need [Rust](https://rustup.rs) (stable, MSVC toolchain) and Visual Studio Build Tools with the "Desktop development with C++" workload.

```powershell
git clone https://github.com/strattao1974/capdial.git
cd capdial
cargo build --release
.\target\release\capdial.exe
```

`cargo test` runs the tests. Some of them open the Settings window and the pop-up for a moment.

Windows has no official way for a program to change the default output, so CapDial uses the same undocumented interface as the Sound control panel. A future Windows update could break that part.

## License

[MIT](LICENSE). The libraries it is built with are listed in [THIRD-PARTY-LICENSES.txt](THIRD-PARTY-LICENSES.txt).

CapDial is not made by or connected with 3Dconnexion. SpaceMouse is their trademark.
