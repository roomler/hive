Block: B00

<!--
One change belongs to one block. Put its id on the first line, in place of B00.
A fix or a contract change is made in the name of the block that owns the path.
CONTRIBUTING.md says what a change may touch.
-->

Ticket: #

<!--
The ticket of the block, or the ticket of the contract change that this pull request carries out.
Write "Closes #" and the number when this change finishes it.
-->

## What changed

## The checklist of the block

<!-- The lines of the ticket's checklist that this change ticks, and how each was checked. -->

## Checks

- [ ] `just ci` passes on this machine.
- [ ] `just owners` passes: the change keeps to the paths of its block and to the shared ones.
- [ ] The tests that the ticket names are part of the change.
- [ ] No fixture, example or log in the change holds a real name, path or value.
