# Windows Virtual Desktop Helper

Back to [Home](https://github.com/dankrusi/WindowsVirtualDesktopHelper)

## Hotkeys Documentation

(as of v2.0)

You can easily define custom hotkeys by configuring custom settings.

Any setting starting with ``hotkeys.`` is considered a hotkey setting.

For example, one can set a hotkey configuration to jump to a specific desktop by setting the following setting:

```
hotkeys.myCustomHotkey1 = "Ctrl + Alt + Shift + D1 = Desktop1"
hotkeys.myCustomHotkey2 = "Ctrl + Alt + Shift + D2 = Desktop2"
```

or use a custom shortcut for prev/next desktop:

```
hotkeys.myCustomKey1: "Alt + W = DesktopForward"
hotkeys.myCustomKey2: "Alt + Q = DesktopBackward"
```

Hotkey settings always define an action:
- ``Desktop1``
- ``Desktop2``
- ``Desktop3...``
- ``DesktopForward``
- ``DesktopBackward``
- ``PreviousDesktop``
- ``MoveWindowToDesktop1``, ``MoveWindowToDesktop2``, …, ``MoveWindowToDesktopForward``, ``MoveWindowToDesktopBackward``, ``MoveWindowToPreviousDesktop``

See [Actions Documentation](https://github.com/dankrusi/WindowsVirtualDesktopHelper/blob/main/docs/Actions.md)
for more information on actions.

See [Settings Documentation](https://github.com/dankrusi/WindowsVirtualDesktopHelper/blob/main/docs/Settings.md)
for how to change the custom configuration.

Note: A hotkey MUST have at least one modifier key (Ctrl, Alt, Shift, Win) and one regular key (A-Z, 0-9, etc). This is due to the nature of the Windows API for global key bindings (for obvious reasons it should not be possible to globally bind just the A key...).

### Most recent desktop

In Settings → Keyboard shortcuts, click the combination next to **Most recent desktop** and press your new shortcut, then enable its toggle. Ctrl, Alt, Shift and Win combinations are supported; Esc cancels recording. The default is Alt + backtick, disabled. Changes save immediately; invalid or occupied shortcuts show an inline error and preserve the previous settings.

After moving from desktop 2 to desktop 5, each press alternates between 2 and 5. Switching normally to another desktop updates the pair. Nothing happens until another desktop has been visited during the current app session.

The configuration file also supports other keys through `feature.useHotKeyToJumpToPreviousDesktop.hotkey`, or through a custom hotkey with the `PreviousDesktop` action. Opening Settings preserves such custom shortcuts; editing this feature's shortcut controls replaces them with a UI selection.

### Hotkeys

#### Modifiers

- ``Ctrl``
- ``Alt``
- ``Shift``
- ``Win``

#### Regular Keys

- ``LButton``
- ``RButton``
- ``Cancel``
- ``MButton``
- ``XButton1``
- ``XButton2``
- ``Back``
- ``Tab``
- ``LineFeed``
- ``Clear``
- ``Return``
- ``Enter``
- ``Menu``
- ``Pause``
- ``Capital``
- ``CapsLock``
- ``KanaMode``
- ``HanguelMode``
- ``HangulMode``
- ``JunjaMode``
- ``FinalMode``
- ``HanjaMode``
- ``KanjiMode``
- ``Escape``
- ``IMEConvert``
- ``IMENonconvert``
- ``IMAccept``
- ``IMEAceept``
- ``IMEModeChange``
- ``Space``
- ``Prior``
- ``PageUp``
- ``Next``
- ``PageDown``
- ``End``
- ``Home``
- ``Left``
- ``Up``
- ``Right``
- ``Down``
- ``Select``
- ``Print``
- ``Execute``
- ``Snapshot``
- ``PrintScreen``
- ``Insert``
- ``Delete``
- ``Help``
- ``D0``
- ``D1``
- ``D2``
- ``D3``
- ``D4``
- ``D5``
- ``D6``
- ``D7``
- ``D8``
- ``D9``
- ``A``
- ``B``
- ``C``
- ``D``
- ``E``
- ``F``
- ``G``
- ``H``
- ``I``
- ``J``
- ``K``
- ``L``
- ``M``
- ``N``
- ``O``
- ``P``
- ``Q``
- ``R``
- ``S``
- ``T``
- ``U``
- ``V``
- ``W``
- ``X``
- ``Y``
- ``Z``
- ``Apps``
- ``Sleep``
- ``NumPad0``
- ``NumPad1``
- ``NumPad2``
- ``NumPad3``
- ``NumPad4``
- ``NumPad5``
- ``NumPad6``
- ``NumPad7``
- ``NumPad8``
- ``NumPad9``
- ``Multiply``
- ``Add``
- ``Separator``
- ``Subtract``
- ``Decimal``
- ``Divide``
- ``F1``
- ``F2``
- ``F3``
- ``F4``
- ``F5``
- ``F6``
- ``F7``
- ``F8``
- ``F9``
- ``F10``
- ``F11``
- ``F12``
- ``F13``
- ``F14``
- ``F15``
- ``F16``
- ``F17``
- ``F18``
- ``F19``
- ``F20``
- ``F21``
- ``F22``
- ``F23``
- ``F24``
- ``NumLock``
- ``Scroll``
- ``LMenu``
- ``RMenu``
- ``BrowserBack``
- ``BrowserForward``
- ``BrowserRefresh``
- ``BrowserStop``
- ``BrowserSearch``
- ``BrowserFavorites``
- ``BrowserHome``
- ``VolumeMute``
- ``VolumeDown``
- ``VolumeUp``
- ``MediaNextTrack``
- ``MediaPreviousTrack``
- ``MediaStop``
- ``MediaPlayPause``
- ``LaunchMail``
- ``SelectMedia``
- ``LaunchApplication1``
- ``LaunchApplication2``
- ``Semicolon``
- ``Plus``
- ``Comma``
- ``Minus``
- ``Period``
- ``Question``
- ``Tilde``
- ``OpenBrackets``
- ``Pipe``
- ``CloseBrackets``
- ``Quotes``
- ``Backslash``
- ``ProcessKey``
- ``Packet``
- ``Attn``
- ``Crsel``
- ``Exsel``
- ``EraseEof``
- ``Play``
- ``Zoom``
- ``NoName``
- ``Pa1``
- ``Clear`` (as v2.1)

### Move a window to a desktop

In Settings → Keyboard shortcuts, enable **Move window shortcuts** to move the active window to desktops 1–9. The default is Ctrl + Shift with the number row, disabled. The complete shortcuts must differ from the number shortcuts that jump to a desktop; equal combinations are rejected.

The number pad only works with modifier keys without Shift, such as Ctrl + Alt: while Num Lock is on, Windows turns Shift + number pad digits into navigation keys like End and Down. With Shift in the modifier keys, the helper does not register number pad shortcuts and Settings dims the Number pad option. This also applies to the number shortcuts that jump to a desktop.

**Move window to the next desktop** and **Move window to the previous desktop** move the active window one desktop to the right or left (defaults Ctrl + Shift + Win + Right and Left, disabled). The window moves and the current desktop stays visible, unless **Follow moved windows** is enabled: then the helper switches to the window's new desktop and keeps it focused. Windows that Windows itself does not allow to move, such as the taskbar or windows of apps running as administrator while the helper is not, stay where they are, and the reason is written to `app.log`.

The configuration file uses `feature.useHotKeyToMoveWindowToDesktopNumber` and its `.hotkey`, `.useDigits`, `.useNumpadDigits` and `.useFunctionKeys` settings, or custom hotkeys with the `MoveWindowToDesktopN` actions:

```
hotkeys.moveToWork: "Ctrl + Alt + Shift + W = MoveWindowToDesktop2"
```
