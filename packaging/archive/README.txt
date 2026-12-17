Hive {version} for {system}

This archive holds one program, {program}, and this file. Hive is a control plane for coding agents.

To install it for your user, with no rights of an administrator, run this in the folder of the archive:

    {run} setup

Setup copies the program to {bin} and puts that folder on your path. It starts the daemon at your logon, and sets the hooks and the status line of Claude Code through `hive setup claude`. A new terminal then finds the program as `hive`, and

    hive doctor

says whether everything is in order, and what to do where it is not.

To take Hive out again:

    hive setup --undo                  keeps your home, {home}
    hive setup --undo --remove-home    removes the home as well

{unsigned}

The checksums of every archive of this release are in SHA256SUMS beside the archives, and the forge holds the attestation of where each was built:

    gh attestation verify {archive} --repo {repository} --signer-workflow {repository}/.github/workflows/release.yml --source-ref refs/tags/v{version}
