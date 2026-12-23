Here is a complete Business Requirements Document (BRD) tailored to your Rust terminal file explorer, incorporating your bottom CLI control bar, floating image viewer, and tabbed document reader.

## Business Requirements Document (BRD)

Project Name: Cross-Platform Terminal File Explorer (Rust)  
Document Version: 1.0  
Status: Draft / Ready for Technical Architecture

### 1\. Executive Summary

The objective of this project is to build a high-performance, keyboard-driven Terminal User Interface (TUI) file explorer in Rust that runs natively on Linux, macOS, and Windows. The application eliminates reliance on mouse interactions by embedding a persistent Linux-compatible Command Line Interface (CLI) at the bottom of the screen, allowing users to execute file operations and control UI navigation identically across all operating systems.

### 2.  Business Goals & Objectives
    

• Unified Cross-Platform Experience: Enable developers and power users to use standard Linux commands (ls, cp, mv, rm, cd, grep) on Windows and macOS without requiring WSL, Cygwin, or third-party shells.  
• 100% Keyboard & CLI Driven: Eliminate mouse dependency by routing all file actions, UI state changes, and navigation through an integrated bottom command bar and keyboard shortcuts.  
• Rich Media & Document Inspection: Provide built-in, zero-context-switch previews for images (via floating overlays) and structured documents like PDF, Markdown, and HTML (via dedicated tabs).  
• High Performance: Ensure instantaneous directory rendering and search across large filesystems with a lightweight, single-binary Rust executable.

### 3.  Target Audience
    

• Software engineers, DevOps engineers, and system administrators working across mixed OS environments (e.g., Windows desktop + Linux servers, or macOS + Linux).  
• Terminal power users seeking a fast, customizable replacement for GUI file managers (Finder, Windows Explorer) and legacy terminal browsers (mc, ranger).

### 4.  Functional Requirements

4.1 Core UI & Layout Architecture

• FR-1.1 Multi-Pane Explorer: The primary workspace shall display directory listings with file metadata (permissions, size, modified date).  
• FR-1.2 Tab Management Bar: A top tab bar shall track active workspaces and open document preview tabs, allowing users to switch, open, or close tabs via keyboard shortcuts or CLI commands (e.g., :tabnew, :tabclose, Ctrl+Tab).  
• FR-1.3 Persistent Bottom CLI Bar: A dedicated command input bar fixed at the bottom of the terminal viewport. Users can focus it at any time (e.g., via : or /) to type commands.  
• FR-1.4 Zero-Mouse Operation: Every UI action (scrolling, selecting, switching tabs, opening previews, navigating image galleries) must be controllable via keyboard bindings and bottom CLI commands.

4.2 Cross-Platform Linux Command Engine

• FR-2.1 Native Command Translation: The bottom CLI shall parse Linux command syntax and execute native Rust OS APIs rather than spawning external shell subprocesses.  
• FR-2.2 Supported Core Commands:  
• Navigation & Listing: cd, pwd, ls (with -l, -a, -h flags), find, grep.  
• File Manipulation: cp (-r), mv, rm (-r, -f, plus optional safe Trash/Recycle Bin routing), mkdir (-p), touch.  
• UI Control Commands: Custom commands mapped to UI actions (e.g., :open <file>, :tab , :next, :prev, :quit).</file>  
<file>• FR-2.3 Path & Attribute Normalization: Automatically translate forward/backward slashes (/ vs ), Windows drive letters (C:), and map Unix hidden files (.dotfile) to Windows FILE_ATTRIBUTE_HIDDEN.</file>  
<file><file>• FR-2.4 Command History & Autocomplete: Support Up/Down arrow command history and Tab path/command autocompletion inside the bottom CLI.</file></file>

4.3 Floating Image Preview Modal

• FR-3.1 Floating Overlay Window: Triggering a preview on an image file (.png, .jpg, .jpeg, .gif, .webp, .bmp) shall open a centered floating modal over the current directory view without losing directory context.  
• FR-3.2 Terminal Graphics Rendering: Render images directly inside the terminal using modern terminal graphics protocols (Kitty graphics protocol, Sixel, iTerm2 inline images) with an automatic Unicode half-block/ASCII fallback for standard terminals (like default Windows Command Prompt).  
• FR-3.3 Directory Gallery Navigation: Within the floating modal, users can cycle through all supported images in the current directory using Next (Right Arrow / n / :next) and Previous (Left Arrow / p / :prev) controls, and close the modal via Esc or :close.

4.4 Tabbed Document Reader

• FR-4.1 Dedicated Document Tabs: Opening readable documents (.pdf, .md, .html, .txt, source code) shall spawn a new tab in the top tab bar rather than a floating overlay.  
• FR-4.2 Format-Specific Rendering:  
• Markdown (.md): Render formatted headings, bold/italics, lists, tables, and syntax-highlighted code blocks.  
• HTML (.html): Strip boilerplate tags and render readable, structured terminal text (similar to w3m or lynx).  
• PDF (.pdf): Extract and display clean, paginated or scrollable text content (with page indicators).  
• Code / Plain Text: Render with line numbers and syntax highlighting.  
• FR-4.3 Reader Controls: Support smooth vertical scrolling (j/k, PageUp/PageDown), in-document text search (/query), and quick tab switching back to the file explorer.

### 5. Non-Functional Requirements
    

• NFR-1 Cross-Platform Compatibility: Must compile and run cleanly on Windows 10/11 (Windows Terminal, PowerShell), macOS (iTerm2, Terminal.app, Kitty, WezTerm), and Linux (GNOME Terminal, Alacritty, Kitty, tmux).  
• NFR-2 Performance & Latency: Directory listing for 10,000+ files must render in under 50ms. UI input latency must remain under 16ms (60 FPS responsiveness).  
• NFR-3 Graceful Terminal Recovery: If the application panics or exits unexpectedly, terminal raw mode and alternate screen buffers must restore cleanly so the user's shell prompt is never corrupted.  
• NFR-4 Distribution: Packaged as a standalone, zero-dependency binary for x86_64 and ARM64 architectures across all three OS platforms.

### 6.  Recommended Rust Crate Ecosystem (Technical Mapping)
    

• TUI & Layout: ratatui + crossterm (Cross-platform terminal manipulation and floating modal rendering).  
• Image Rendering: ratatui-image + image crate (Handles Kitty/Sixel/iTerm2/Halfblock protocols automatically).  
• Document Parsing: pulldown-cmark (Markdown), html2text (HTML), pdf-extract or lopdf (PDF text extraction), syntect (Syntax highlighting).  
• Filesystem & Search: walkdir, ignore, grep-searcher, fs_extra, trash.  
• Command Parsing: clap or nom (For parsing bottom CLI commands and flags).

### 7.  Out of Scope (v1.0)

• Mouse click, drag-and-drop, or scroll-wheel event handling.  
• In-app binary editing (hex editor) or WYSIWYG document editing (read-only previewing only).  
• Remote filesystem mounting (SSH/SFTP/FTP/SMB) — reserved for v2.0.  
If you'd like to move forward, I can generate:  
A System Architecture & Crate Dependency Blueprint (Cargo.toml + module structure)The UI Wireframe & State Machine showing how the Bottom CLI, Floating Image Modal, and Document Tabs interactThe Starter Rust Code for the bottom CLI parser and TUI layout  
Let me know which artifact you want next!

* * *

## Explore More

To make your Rust terminal file explorer stand out as a true daily-driver power tool, you can expand beyond basic file management and document previews into CLI workflow automation, developer integrations, and smart UI utilities.  
Here are high-value features tailored to your zero-mouse, bottom-CLI, multi-tab architecture:

### 8.  Bottom CLI Superpowers (Power-User Workflow)

Since the bottom CLI is your primary control engine, turning it into a mini-shell with TUI awareness unlocks massive productivity:  
• Visual Selection Piping (\$SEL / \$DIR Variables): Allow users to select multiple files in the explorer (using Space or :mark \*.png) and reference them in the bottom CLI using special variables—for example, :cp \$SEL ./backup/ or :tar -czf archive.tar.gz \$SEL.  
• Command Chaining & Macros (&& and ;): Support chaining Linux commands and UI commands together in one line, such as mkdir -p dist && cp \*.pdf dist/ && cd dist.  
• Command Palette & Fuzzy Autocomplete: When typing : in the bottom bar, show a floating autocomplete popup listing matching Linux commands, UI actions (:tabclose, :split), and local file paths with fuzzy matching (nucleo crate—the engine used by Helix editor).  
• Undo / Redo Stack (:undo): Maintain an in-memory transaction log of file operations (mv, cp, rename, trash) so users can type :undo in the bottom CLI to reverse accidental file moves or deletions.

### 9. Enhanced Floating Image & Media Modal

Upgrade your floating preview overlay from a basic viewer into a lightweight media inspector:  
• EXIF & Image Metadata Footer: Display image resolution (1920x1080), color depth, file size, and camera/creation metadata directly along the bottom border of the floating modal.  
• Zoom & Pan Controls: Add + / - (or :zoom 150) to zoom into high-resolution images and h/j/k/l to pan around inside the floating window.  
• Side-by-Side Image Diff Mode: Allow selecting two images and running :diffimg to open a split floating modal comparing them side-by-side (great for designers and frontend developers).  
• Archive Peek Modal: Reuse the floating modal architecture for .zip, .tar.gz, and .7z files—pressing Enter peeks inside the archive tree without extracting it, and :extract unpacks it.

### 10. Advanced Tabbed Document & Data Readers

Expand your tabbed reader beyond PDF, Markdown, and HTML to cover common developer and data files:  
• Interactive CSV / JSON / Parquet Table Viewer: Opening a .csv or .json file spawns a tab with an interactive spreadsheet-like table (ratatui Table widget), allowing users to sort columns (:sort col_name) or filter rows (/error) right in the terminal.  
• Markdown Live Table of Contents (TOC): In Markdown tabs, add a collapsible side-outline (:toc) so users can jump directly between # Headings in large documentation files.  
• PDF Page Jump & Text Export: Add :page 12 to jump to specific PDF pages, and :export txt to dump extracted PDF text into a .txt file in the current directory.  
• Split-Pane Tab Comparison (:vsplit): Allow viewing two tabs side-by-side (e.g., README.md on the left tab, main.rs on the right tab) for reference while working.

### 11.  Developer & Cross-Platform Integrations

Because your target users work across Windows, macOS, and Linux, native developer awareness makes the tool indispensable:  
• Built-in Git Status & Diff Tab (git2 crate):  
• Display Git branch and file status badges (M Modified, U Untracked, S Staged) directly next to filenames in the explorer.  
• Typing :git diff opens a syntax-highlighted diff tab; :git log opens a commit history tab.  
• Cross-Platform Bookmark Workspaces (:mark / :jump): Save frequently used directories across OSes (e.g., :bookmark work maps to C:\\Users\\Dev\\Projects on Windows and ~/projects on macOS/Linux) and jump instantly with :jump work.  
• Cross-Platform Clipboard Integration (arboard crate): Support :yank path (copies full OS path to system clipboard) or :yank content (copies file text/image directly to Windows/macOS/Linux clipboard).  
• Background Task Queue (&): Running heavy operations like cp -r huge_folder/ backup/ & runs asynchronously in a background Tokio thread, displaying a live progress spinner in the bottom status bar without freezing UI navigation.  
Which of these feature areas would you like to dive into next? I can:  
• Update the BRD document with your favorite features prioritized into v1.0 (MVP) vs v2.0  
• Provide the Rust crate recommendations & architecture for specific features (e.g., CSV table viewer, Git integration, or \$SEL CLI variable engine)  
• Generate the Starter Rust Code to begin building the core application