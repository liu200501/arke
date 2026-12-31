# Changelog

## 0.15.2 (2026-12-28)

### What works differently now

- `Changed` Selecting in the Recycle Bin works as it does in a folder: a press selects at once, the arrow keys with Shift or Ctrl select a range or only move, and dragging a rectangle with Ctrl held flips what it reaches
- `Changed` In the Recycle Bin, double-clicking the line between two columns fits the column to its content, as in a folder, and Ctrl+numpad plus fits them all
- `Changed` The Recycle Bin follows the settings for items as folders do: check boxes, row density, hidden file extensions and selecting by pointing, and it marks the words searched for in the names
- `Changed` "List all" in the list of tags finds what has the tag anywhere on the computer instead of only below the folder shown, and says how many can't be found right now, such as those on a drive that isn't connected <!-- issues: 312, 2898 -->
- `Changed` The Type column no longer disappears in a narrow split pane: it goes behind the other columns, a scroll to the right away <!-- issues: 3010 -->
- `Changed` The collapsed sidebar opens again when the pointer rests anywhere on it, and Settings can keep that to the window's left edge <!-- issues: 1533, 2827 -->

### Sidebar and Home

- `Fixed` A folder with very many subfolders shows all of them in the sidebar, not only the first ones, and opens sooner there
- `Fixed` Fix some phones showing a long device path instead of a name <!-- issues: 2956 -->
- `Fixed` The collapsed sidebar shows your network places too, each with the first two letters of its name <!-- issues: 2884 -->
- `Fixed` Sidebar rows no longer stay dimmed after a taller window brings them fully into view

### Tabs, panes and windows

- `Fixed` Every tab closed in a window can be reopened, not only the latest ones
- `Fixed` Fix pinned tabs being lost when their window was closed before another one <!-- issues: 2953 -->
- `Fixed` The names of pinned tabs are as large as those of the other tabs <!-- issues: 3024 -->
- `Fixed` Fix the place shown while dragging a tab to the side covering the preview pane or part of the other side <!-- issues: 3097 -->
- `Fixed` Fix the mouse wheel not scrolling the tabs on top while the pointer is just above or below them

### Context menu

- `Fixed` The menu of an item in the Recycle Bin works as a folder's does: it opens when the right button is let go, and while it is open the list behind it doesn't answer the keyboard
- `Fixed` Fix the commands of a submenu pinned from another program, such as Bandizip, failing to run <!-- issues: 2921, 2951 -->
- `Fixed` When customizing the menu order, a second click on an open group or "More options" closes it
- `Fixed` When customizing the menu order, items that move together, such as those for the other pane, all follow the pointer instead of seeming to disappear
- `Fixed` Windows' own commands added to the right-click menu, such as "Delete permanently", work instead of saying "Not implemented" <!-- issues: 3000 -->
- `Fixed` In Slovak, the Shelf is no longer called the police <!-- issues: 3058 -->
- `Fixed` Commands of one program that differ only in the type of file they make, such as "Add to photos.zip" and "Add to photos.7z", can each be pinned to the main menu <!-- issues: 3054 -->
- `Fixed` A pinned command from the submenu of an app that answers after all others, such as an antivirus, shows in the main menu <!-- issues: 3054 -->

### Views, icons and appearance

- `Fixed` The size and the types of a selection are also shown in folders with many thousands of items
- `Fixed` Fix a folder staying faded after it was opened with the pointer on a tag <!-- issues: 2934 -->
- `Fixed` Check boxes and the arrows that expand folders are easier to click: the row's whole height and the space beside them count too
- `Fixed` The row with the path bar and its buttons no longer flickers without end at some window and sidebar widths, which happened at scales such as 125 % <!-- issues: 3042 -->

### Preview

- `Fixed` The preview of a long Markdown file shows all of it, not only its beginning, and all of its pictures
- `Fixed` Fix the preview of a long text file inside an archive stopping partway <!-- issues: 2940 -->
- `Fixed` Fix blank room in the preview of a long text file after jumping to its end
- `Fixed` DNG photos converted from another camera format show a thumbnail and a preview <!-- issues: 2980 -->
- `Fixed` Thumbnails and previews of JPEG XL pictures with a transparent background no longer turn it black <!-- issues: 3014 -->

### Search

- `Fixed` Searching inside files no longer leaves out big text files, big documents or the last pages of long PDFs, and says how many files couldn't be searched
- `Fixed` The "Code" type filter now finds notebooks, project files, build files and many more kinds of source and script files <!-- issues: 2969 -->
- `Fixed` Searching file contents finds text in more PDFs, whose fonts give their letters only in a table meant for copying and searching <!-- issues: 2970 -->

### File operations and archives

- `Fixed` Undo reaches back to the first file operation since Arke was started
- `Fixed` Every file in a very large cloud folder shows its sync status, and big cloud folders take less work to keep up to date
- `Fixed` Extracting or pasting no longer fails now and then with "path not found" when another operation starts at the same moment
- `Fixed` Resting the mouse on an item in the Recycle Bin says its type, its size, when it was deleted and where it was, in Details too
- `Fixed` A Recycle Bin with very many items is sorted in the background, so the window keeps responding while it is listed or another column is chosen
- `Fixed` A selection box held still past the edge of a list keeps scrolling it, without having to move the mouse <!-- issues: 2995 -->
- `Fixed` A long file name no longer pushes the close button out of the Properties window <!-- issues: 2993 -->
- `Fixed` With "Open folders in Arke" on, folders you open in File Explorer on another program's own drive also stay in File Explorer when Arke can't read that drive
- `Fixed` Copying, moving, deleting or undoing a very large number of files at once starts without a long wait
- `Fixed` The size on disk in Properties counts files compressed by Windows with `compact /exe` or an app such as CompactGUI as what they really take
- `Fixed` Going into the folders of a phone in File Explorer no longer opens one more window each time while folders open in Arke <!-- issues: 3004 -->
- `Fixed` "Open containing folder" in qBittorrent and other programs that ask for a new window selects the file again <!-- issues: 3060 -->
- `Fixed` With several windows open, a file shown in its folder is selected in the window the folder opened in, not in another one <!-- issues: 3065 -->
- `Fixed` Recent folders follow a folder renamed or moved in Arke, as favorites and tabs do <!-- issues: 3045 -->
- `Fixed` Copying a folder from a drive a cloud program provides, such as Google Drive, no longer fails with "The parameter is incorrect"
- `Fixed` A disc that can't be read now offers File Explorer, for burning when it is blank, instead of an error page with "Format" <!-- issues: 3078 -->
- `Fixed` A file deleted by a program that uses its short (8.3) name, as some file shredders do, leaves the list right away <!-- issues: 3068 -->
- `Fixed` "Show in folder" in other programs selects the file also when it has to start Arke first <!-- issues: 3060 -->

### Network locations

- `Fixed` Very large folders on an FTP server are listed whole
- `Fixed` Network folders with very many items also show what was added or deleted elsewhere when you come back to Arke, and a connection lost meanwhile no longer makes items disappear from the list
- `Fixed` Say that a file opened from a server or phone is a copy, and changes to it aren't saved back
- `Fixed` Open phones that refuse full access, for reading at least, as File Explorer can <!-- issues: 2960 -->
- `Fixed` Replacing a file works on FTP servers that don't list the exact time of their files, where it was refused as a name already taken
- `Fixed` A mapped network drive whose server goes away while Arke is running is now shown with a red cross, as File Explorer shows it <!-- issues: 3029 -->
- `Fixed` "Remove from this list" now removes a network location that Windows lists, with Undo, and one removed in File Explorer leaves Arke at once <!-- issues: 3074 -->

### Keyboard shortcuts

- `Fixed` Typing letters in the Recycle Bin jumps to the item whose name starts with them, as in a folder, with a Chinese, Japanese or Korean input method too
- `Fixed` Ctrl+D and your own shortcuts for deleting now work in the Recycle Bin, with the same confirmation as Delete <!-- issues: 2997 -->

### Settings, updates and more

- `Fixed` The Spanish texts read more naturally and address you formally throughout, with corrections from a native speaker
- `Fixed` An update that something on the PC blocks halfway no longer leaves you without Arke: the version from before starts again and takes its place back as soon as it can <!-- issues: 3043 -->

## 0.15.1 (2026-12-26)

### Fixes

- Deleting items refreshes the list at once
- PDF preview pages turn reliably
- Portable mode can use Windows integration

## 0.14.2 (2026-12-20)

### Fixes

- A fix

## 0.4.0 (2026-12-10)

### Features

- What's new leads with cards
- Another feature

### Fixes

- Fix one

## 0.3.0 (2026-11-13)

### Features

- Tabs can be reordered by dragging

### Fixes

- An older fix

## 0.1.0 (2026-10-01)

### Fixes

- The first release
