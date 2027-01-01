[Disclosure: AI Generated tool]

## Rustlings GUI Tool

I love Rustlings — and Rust — but found going between the CLI and IDE a bit tiring, so I whipped up a little GUI which runs the program on the left and the relevant code on the right. It updates on save so you can get instant feedback. It also has links to the Rustlings page and the Rust page.

I have made it available for Mac, Windows and Linux users as a public repo for others to do with it what they wish.

[Watch the 12-second demo](docs/demo.mp4) · [Keyboard controls](MANUAL.md)

## Installation

If Rustlings and Cargo are already installed, run this once in Terminal on Mac or Linux, or PowerShell on Windows.

```sh
cargo install --git https://github.com/Labern/rustlings-gui.git --locked
```

Cargo installs `rustlings-gui` with the editor bundled. The first build can take a few minutes. If you prefer to clone the repository, use these commands instead.

```sh
git clone https://github.com/Labern/rustlings-gui.git
cd rustlings-gui
cargo install --path . --locked
```

## Run

Close any standalone Rustlings session for this course. Open a terminal in the folder where you normally run `rustlings`. It contains `Cargo.toml` and the `exercises` directory. Run this each time you want to practise.

```sh
rustlings-gui
```

Save with **⌘S** on Mac or **Ctrl+S** on Linux and Windows. After a pass, click **Next** to record it and move on. You can also open the same exercise in VS Code from the file menu.

## Platform instructions

### Mac

Use Terminal for the install command above. If prompted for Apple’s command line tools, run `xcode-select --install` and complete the installer first. Open Terminal in your Rustlings folder and run `rustlings-gui`. A native window opens. Save with **⌘S** and quit with **⌘Q**.

### Linux

Use a desktop terminal with a default browser and `xdg-open`. On Debian or Ubuntu, the package for `xdg-open` is `xdg-utils`. After installation, run `rustlings-gui` in your course folder. The editor opens in your browser. Save with **Ctrl+S**. Keep the terminal open until you finish, then press **Ctrl+C** in that terminal.

### Windows

Use PowerShell on Windows 10 or 11 with the standard MSVC Rust toolchain. After installation, open your Rustlings folder in File Explorer, type `powershell` in the address bar and press Enter. Run `rustlings-gui` in the new PowerShell window. Save with **Ctrl+S**. The desktop window uses [Microsoft Edge WebView2](https://developer.microsoft.com/microsoft-edge/webview2/). If you prefer your browser, run `rustlings-gui --web`.

## Uninstall

Close the GUI. On Mac, Linux or Windows, run this from any folder.

```sh
cargo uninstall rustlings-gui
```

This removes the Cargo-installed GUI. Rustlings, your exercise files and your saved progress stay in place. To continue in the terminal, run `rustlings` in the same course folder.

## How progress works

The GUI reads the same exercises and `.rustlings-state.txt` as the [Rustlings CLI](https://rustlings.rust-lang.org/usage/). Saves rerun the active exercise. You choose when to advance. Opening another exercise does not mark the previous one complete.

To switch back, close the GUI and run `rustlings` in the same directory. Keep one Rustlings session active per course. If you move computers, copy the course including the hidden progress file after closing it. There is no cloud sync.

## Links

[Rustlings](https://rustlings.rust-lang.org/) · [Rust](https://rust-lang.org/) · [The Rust Book](https://doc.rust-lang.org/book/)

## Example

Image below of the Mac version.

<img width="1512" height="950" alt="image" src="https://github.com/user-attachments/assets/778eb405-e1a7-4df3-8200-30d7d312ef2f" />

## Troubleshooting

- **Command not found** — reopen your terminal and check that Cargo’s bin directory is on PATH. Its usual location is `$HOME/.cargo/bin` on Mac and Linux or `%USERPROFILE%\.cargo\bin` on Windows.
- **Course not found** — run the command in the same folder you use for Rustlings. Or pass the folder explicitly with `rustlings-gui --workspace "path to your course"`.
- **Use a browser** — run `rustlings-gui --web`. On Mac this opens Chrome. The server listens on this computer only. Keep the invitation private and only open trusted courses. Rustlings compiles and runs local code.
- **Update** — rerun the install command with `--force`.

## Development

See [development and tests](DEVELOPMENT.md) to change the editor.

## Licence

[MIT](LICENSE). This independent project is unaffiliated with the Rust Project. Install Rustlings separately. Its exercises and answers are excluded from the app. The demo shows a sample from [Rustlings under MIT](LICENSE-RUSTLINGS). See the [dependency notices](THIRD-PARTY.txt) and [DM Sans licence](ui/LICENSE-dm-sans.txt).
