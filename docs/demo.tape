# Recorded live against a public checkout; nothing here is scripted output.
#
#   cargo build --release
#   git clone --depth 1 https://github.com/ratatui/ratatui /tmp/spacemap-demo/ratatui
#   vhs docs/demo.tape        (run from the repository root)

Output docs/assets/demo.gif

Set Shell bash
Set Theme "Catppuccin Mocha"
Set FontSize 14
Set Width 1100
Set Height 780
Set Padding 20
Set Framerate 30
Set TypingSpeed 50ms

# Setup, hidden: release binary on PATH, work inside the demo folder, bare prompt.
Hide
Type `export PATH="$PWD/target/release:$PATH" && cd /tmp/spacemap-demo && PS1='$ ' && clear`
Enter
Sleep 500ms
Show

# 1. The text tree, coloured because stdout is a terminal.
Type "spacemap -d 2 -n 5 ratatui"
Sleep 400ms
Enter
Wait+Screen@20s /Biggest files/
Sleep 3s

# 2. The interactive browser.
Type "clear"
Enter
Type "spacemap --tui ratatui"
Sleep 400ms
Enter
Wait+Screen@20s /Largest files in this folder/
Sleep 1500ms

# Poster frame: the top level, second row selected.
Down
Sleep 900ms
Screenshot docs/assets/demo-poster.png
Up
Sleep 900ms

# Open two folders, then back out.
Enter
Sleep 1500ms
Enter
Sleep 1500ms
Down
Sleep 700ms
Down
Sleep 1200ms

Left
Sleep 1200ms
Left
Sleep 1200ms
Type "j"
Sleep 600ms
Type "j"
Sleep 1200ms
Type "q"
Sleep 1500ms
