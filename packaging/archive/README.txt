Hive {version} for {system}

This archive holds one program, {program}, and this file. Hive is a control plane for coding agents.

To install it for your user, with no rights of an administrator, run this in the folder of the archive:

    {run} setup

Setup copies the program to {bin} and puts that folder on your path. It starts the daemon at your logon, and sets the hooks and the status line of Claude Code through `hive setup claude`. A new terminal then finds the program as `hive`, and

    hive doctor

says whether everything is in order, and what to do where it is not. The cockpit stands in the browser and in the terminal:

    hive open
    hive tui

Where you install Claude Code after Hive, run it once, and then `hive setup claude`.

To upgrade, run the setup of the archive of a newer version in the same way. Your home and its history stay.

To take Hive out again:

    hive setup --undo                  keeps your home, {home}
    hive setup --undo --remove-home    removes the home as well

{unsigned}

The steps of each system, with the download and its check, are on the page docs/install.md of this version:

    https://github.com/{repository}/blob/v{version}/docs/install.md

The checksums of every archive of this release are in SHA256SUMS beside the archives, and that check needs nothing else. The forge also holds the attestation of where each was built, which its command line gh reads once it is signed in to an account (gh auth login):

    gh attestation verify {archive} --repo {repository} --signer-workflow {repository}/.github/workflows/release.yml --source-ref refs/tags/v{version}
