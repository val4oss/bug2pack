# bug2pack

bug2pack connects the Bugs a package maintainer works on with the Packages
they affect, across Codestreams and Build Services.

## Language

### People

**Maintainer**:
The person responsible for one or more **Packages**, and the primary user of
bug2pack.
_Avoid_: Packager, developer, user

### Bugs

**Bug**:
A single tracked record on a **Bug Tracker**.
_Avoid_: Bug report, issue, ticket

**Bug Tracker**:
A system that holds **Bugs**, such as SUSE Bugzilla, SUSE Jira or GitHub.
_Avoid_: Bug server, Bugzilla (when meaning the general concept)

**Bug ID**:
The unique identity of a **Bug**: a prefix naming its **Bug Tracker**, `#`,
then the tracker's own identifier (e.g. `bsc#123456`, `jsc#PED-123`,
`gh#owner/repo#12`). `boo#` and `bnc#` are other spellings of `bsc#`.
_Avoid_: Bug number, slug

**Status**:
Where a **Bug** stands in its **Bug Tracker**'s workflow, as that tracker
names it (e.g. `IN_PROGRESS`). Every Status is either **Open** or **Closed**.
_Avoid_: State

**Open** / **Closed**:
The tracker-independent meaning of a **Status**: whether work on the **Bug**
is still expected.
_Avoid_: Active, done, resolved (when meaning Closed in general)

**Resolution**:
Why a **Closed** **Bug** was closed, as its **Bug Tracker** names it (e.g.
`FIXED`, `WONTFIX`).
_Avoid_: Reason, outcome

**Deadline**:
The date by which work on a **Bug** is expected to be completed, when its
**Bug Tracker** records one.
_Avoid_: Due date

**Comment**:
A message posted on a **Bug**, optionally replying to an earlier Comment.
_Avoid_: Note (a Note is never posted)

**Private Comment**:
A **Comment** visible only to a restricted group on its **Bug Tracker**. A
**Reply** to a Private Comment is private unless the **Maintainer**
explicitly makes it public.
_Avoid_: Internal comment, hidden comment

**Thread**:
A root **Comment** together with all the Comments that reply to it, directly
or indirectly.
_Avoid_: Conversation, discussion

**Reply**:
A **Comment** that answers a specific earlier Comment.
_Avoid_: Answer, response

**Needinfo Request**:
A request, recorded on a **Bug**, asking a specific person for information.
_Avoid_: Needinfo flag, info request

**Activity**:
The chronological record of field changes made to a **Bug**.
_Avoid_: History, changelog (a changelog belongs to a **Package**)

**Role**:
How a person is involved in a **Bug**: assignee, reporter, CC, or
requestee of a **Needinfo Request**. An email search reports the Role that
matched for each Bug.
_Avoid_: Relation, capacity

**CVE**:
A public vulnerability identifier (e.g. `CVE-2024-1234`). A **Bug** may
track one or more CVEs; a CVE is never itself a Bug.
_Avoid_: Vulnerability, security bug

### Packages

**Package**:
A source package, identified by its name alone (e.g. `curl`), independent of
any **Codestream**. Binary RPMs are not Packages; they map back to their
source Package.
_Avoid_: RPM, binary package

**Changelog Reference**:
A mention of a **Bug ID** or **CVE** in a **Package**'s changelog within a
given **Codestream**; a fact read from the **Build Service**, not something
the **Maintainer** sets.
_Avoid_: Linked bug, fix reference

**Codestream**:
A product line in which a **Package** is maintained, with its own version of
that Package (e.g. `openSUSE:Factory`, `SUSE:SLE-15-SP6:Update`).
_Avoid_: Project, branch, distribution

**Build Service**:
A system that hosts **Codestreams** and builds their **Packages**; OBS and
IBS are two instances of it.
_Avoid_: OBS (when meaning the general concept)

### Annotations

**Annotation**:
Anything the **Maintainer** attaches to a **Bug** that lives only on their
machine: a **Tag**, a **Note** or a **Package Link**.
_Avoid_: B2P data, metadata, extra data

**Package Link**:
An **Annotation** stating that a **Bug** concerns a **Package**. Package
Links can be suggested, but exist only once the **Maintainer** accepts them.
_Avoid_: Linked package, mapped package

**Tag**:
An **Annotation**: a short label the **Maintainer** puts on a **Bug**.
_Avoid_: Label, keyword

**Note**:
An **Annotation**: free text about a **Bug**, never posted to the **Bug
Tracker**.
_Avoid_: Comment, memo

### Organising Bugs

**Saved Search**:
A named query sent to a **Bug Tracker**; it decides which **Bugs** are
fetched.
_Avoid_: Section, filter, saved research

**Group**:
A named set of **Bugs** filled automatically by a **Rule**, drawn from the
results of **Saved Searches** and from Bugs carrying an **Annotation**. A Bug
may belong to several Groups.
_Avoid_: Section, category, regroup

**Rule**:
A condition over a **Bug**'s fields and **Tags** that decides membership of
a **Group**.
_Avoid_: Auto rule, filter
