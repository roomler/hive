# Install Hive

Hive is one program. It is installed for one user, with no rights of an administrator, and it takes itself out again. Every version is on the [releases](https://github.com/roomler/hive/releases) of the repository, with one archive for each kind of machine:

| Machine | Archive |
|---|---|
| Windows on x86_64 | `hive-<version>-x86_64-pc-windows-msvc.zip` |
| macOS on Apple silicon | `hive-<version>-aarch64-apple-darwin.tar.gz` |
| Linux on x86_64 | `hive-<version>-x86_64-unknown-linux-gnu.tar.gz` |
| Linux on aarch64 | `hive-<version>-aarch64-unknown-linux-gnu.tar.gz` |

Take the steps of your system in one terminal, in the folder of your downloads. The first line names the version, `0.1.0-rc.1` here: put the newest of the releases in its place. Run no step as an administrator or as root, since setup refuses that. `setup --dry-run` in the place of `setup` prints what setup would do, and does nothing.

## Windows

In PowerShell. Download the archive and the list of checksums:

```powershell windows get
$version = '0.1.0-rc.1'
$archive = "hive-$version-x86_64-pc-windows-msvc.zip"
$from = "https://github.com/roomler/hive/releases/download/v$version"
Invoke-WebRequest -UseBasicParsing "$from/$archive" -OutFile $archive
Invoke-WebRequest -UseBasicParsing "$from/SHA256SUMS" -OutFile SHA256SUMS
```

Check the archive. The line prints `True`, and an archive for which it does not is not to be used:

```powershell windows check
(Get-Content SHA256SUMS) -contains "$((Get-FileHash $archive).Hash.ToLower())  $archive"
```

Unpack it into a folder of its own:

```powershell windows unpack
Expand-Archive $archive "hive-$version"
Set-Location "hive-$version"
```

Install it:

```powershell windows setup
.\hive.exe setup
```

## macOS

Download the archive and the list of checksums:

```sh macos get
version=0.1.0-rc.1
archive=hive-$version-aarch64-apple-darwin.tar.gz
from=https://github.com/roomler/hive/releases/download/v$version
curl -fLO "$from/$archive"
curl -fLO "$from/SHA256SUMS"
```

Check the archive. The line ends with `OK`, and an archive for which it does not is not to be used:

```sh macos check
shasum -a 256 -c SHA256SUMS --ignore-missing
```

Unpack it into a folder of its own:

```sh macos unpack
mkdir "hive-$version"
tar xzf "$archive" -C "hive-$version"
cd "hive-$version"
```

Install it. A download of a browser bears a mark for which macOS refuses the program; `xattr -d com.apple.quarantine ./hive` takes it off first, and a download of `curl` bears none:

```sh macos setup
./hive setup
```

## Linux

Download the archive and the list of checksums:

```sh linux get
version=0.1.0-rc.1
archive=hive-$version-$(uname -m)-unknown-linux-gnu.tar.gz
from=https://github.com/roomler/hive/releases/download/v$version
curl -fLO "$from/$archive"
curl -fLO "$from/SHA256SUMS"
```

Check the archive. The line ends with `OK`, and an archive for which it does not is not to be used:

```sh linux check
sha256sum -c SHA256SUMS --ignore-missing
```

Unpack it into a folder of its own:

```sh linux unpack
mkdir "hive-$version"
tar xzf "$archive" -C "hive-$version"
cd "hive-$version"
```

Install it:

```sh linux setup
./hive setup
```

On a server where nobody stays logged in, the system ends the daemon as you log out. `loginctl enable-linger` keeps it running.

## The first look

Setup copies the program into your own folder of programs and puts that folder on your path, so open a new terminal. It starts the daemon now and at each logon, and it sets the hooks and the status line of Claude Code. The first command says whether all of that is in order, and for each thing that is not, what to do:

```sh every
hive doctor
hive status
```

`hive doctor` says each check as it ends. On a home with millions of events the check of the database takes half a minute or longer, and the doctor says so before it begins. Where the log lost an event, that check warns until you have accepted it with `hive db accept`, or a backup is back. Where the database is damaged, the check fails and says what the next start of the daemon does with it: mostly it tries to make [a new one](concepts/storage.md#a-damaged-file) of what still reads and keeps the damaged one beside it. Where that start makes none, it says why. The check says it too where that can be known without the start, and whether the start goes on with the damaged one or refuses it. After a reason of the moment, as a full disk or a program that holds the file, the next start tries again: do what the reason names, and then run `hive daemon restart`. Else a backup is the way back. For as long as a replaced file lies in the home the check warns, with the time, the number of the events that are known to be lost and the path, so that you can look at the disk and delete the file.

Hive sees the sessions of Claude Code that start from then on, and those before Hive too: setup lists the folder `projects` of the profile, where Claude Code keeps the transcripts of its sessions, and Hive reads them to show past sessions. Setup says which folder it is, how many conversations are in it and how large they are. What Hive reads stays on this machine, in the home of Hive. `hive setup --no-import` leaves the past sessions out, also at every later setup, and `hive import transcripts <folder>` lists a folder of them by hand.

Where you install Claude Code after Hive, run `claude` once and then:

```sh later
hive setup claude
```

A profile of Claude Code in another folder is named with `--config-dir <folder>`.

The cockpit stands in the terminal and in the browser:

```sh look
hive tui
hive open
```

Where no browser is there or it shows no page, the address is printed, with a code that holds for one minute:

```sh every
hive open --print
```

Run it in a terminal of your own. A page shows every conversation, so `hive open` is refused in the shell of a session.

The daemon listens on the machine itself alone. To see the page of a server on your own machine, forward its port, with the same number on both sides, since the daemon refuses a request that names another. `hive daemon status` on the server says the port:

```sh tunnel
ssh -L <port>:127.0.0.1:<port> <server>
```

Then open in your own browser the address that `hive open --print` prints on the server. A server that hides the processes of its users from each other opens no page this way, since the daemon cannot see which program asks: work there with `hive tui`. Where the daemon runs in WSL with mirrored networking, a browser on Windows opens none either, for the same reason: work with `hive tui` in a terminal of WSL.

## An upgrade

Download, check and unpack the new version as above, and run its `setup`. It stops the daemon, also one that runs from another folder, puts the new program in the place of the old one and starts the daemon again. A page of Hive that was open then asks for a new code, which `hive open` gives. Where the new daemon does not come up, setup starts the one that ran before, or its last line says how to start one. Where another `hive` stands before the one of setup on your path, setup names it as its last word. Your home, with its history, stays. Sessions of Claude Code that run go on, and their hooks run the new program. A version older than the one that wrote your history is refused before anything changes. One setup or undo at a time works on a home: a second one says that another is at work, and changes nothing.

## Take Hive out

```sh undo
hive setup --undo
```

It takes out the hooks and the status line, and puts your own status line back; then the start at logon, the folder on your path and, last of all, the program. A hook of which undo cannot show that it is this Hive's stays, as one that names its home by a variable or in which you changed the words behind the program, and so does the program then: undo names the file and the line, and goes on once you took the hook out. It keeps your home, `~/.hive`, or `%USERPROFILE%\.hive` on Windows, with the history. To remove that as well, say so in the same command, since afterwards the program is gone:

```sh undo
hive setup --undo --remove-home
```

That takes away what Hive made in the home, and then the folder where it is empty. What you put there yourself stays, and the command names it: the definitions that you wrote, such as `rules.toml`, `prices.toml` or `accounts.toml`, and every other file of yours, also one that lies in a folder of Hive's. A link that you made in the place of a file or a folder of Hive's, as for logs on another disk, goes as a link, and what it leads to stays. With `--dry-run` behind the same words, the command says all of this and removes nothing.

What Hive made is told by its name, as `open.html` or `vault/files`, and the database and `ids.json` by what they hold. So a file that you gave such a name in the home yourself goes too, and so does a `hive.db` in which nothing was ever written, as a first start that was killed leaves it. `hive setup` keeps that from happening to files that were there before: it takes no folder for a home that holds something under one of those names and is no home of Hive, names what it found, and changes nothing. Choose another folder then. What an earlier Hive left without its database and its ids is told by what it holds, and is no reason to refuse: setup says that it found it and goes on, and undo takes it away. That is so where you deleted the home by hand and a session of Claude Code with Hive's hooks made it again, so close Claude Code before you delete a home. Undo takes nothing from a home in which a daemon runs. Where a disk is mounted at the home itself, all that Hive made goes and the empty folder stays. Leave the home alone while undo runs: a folder that another program changes for a link in that moment may be followed.

Where the folder of a profile that Hive set up is not there, undo keeps the program, since hooks in it may run it still, and ends with 1. One that you renamed is cleaned at its new place, with `--config-dir <folder>`. Then, as for one that you deleted for good, name its old folder with `--gone`, as in `hive setup --undo --gone <folder>`. Say that only of a folder that is no longer anywhere: undo cannot see it, and the hooks of a profile that is still there would call a program that is gone.

Where the program is gone already, the one in the unpacked archive does the same: `./hive setup --undo --remove-home`, or `.\hive.exe` on Windows.

## What is not signed

The builds carry no signature of a publisher yet. What each system shows for that:

- **Windows.** SmartScreen may show "Windows protected your PC" as the program first runs from the download: "More info", then "Run anyway". Smart App Control, where it is on, refuses a program without a signature, and has no exception for one program. Endpoint protection may hold the program for a scan as it first starts.
- **macOS.** Gatekeeper refuses a program that a browser downloaded and that Apple has not notarised. Take the mark off as above, or allow the program once under System Settings, Privacy and Security, "Open Anyway".
- **Linux.** The system shows nothing.

Setup writes the program into a new file, so no mark of the download is on the installed one. That each archive was built by the workflow of this repository, from the tag of its version, is attested. The command line of GitHub checks it, and needs an account that is signed in, with `gh auth login`; without one, the check of the sum above is the one to make:

```sh attest
gh attestation verify <archive> --repo roomler/hive --signer-workflow roomler/hive/.github/workflows/release.yml --source-ref refs/tags/v<version>
```

## What is sent where

Hive sends nothing off your machine: no figure of its use, no report of a fault, and no question whether a newer version is there. What it observes stays in the database of your home. The one exception is yours to make: a file `export.toml` in the home switches on the [export of telemetry](concepts/observability.md) to the collector that it names.
