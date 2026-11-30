# Annotations are local-only

Tags, Notes and Package Links (Annotations) are stored only on the
Maintainer's machine, keyed by Bug ID, and are never written to the Bug
Tracker. SUSE Bugzilla offers personal tags and a whiteboard, but using them
would tie Annotations to one tracker, while bug2pack must behave the same
across Bugzilla, Jira and GitHub. Annotations must also stay private.

## Consequences

- Annotations do not follow the Maintainer to another machine; sync is out of
  scope for now.
- Bugzilla personal tags and the whiteboard are not read as Tags.
- Annotations live in their own database, separate from the disposable cache,
  so clearing or rebuilding the cache can never destroy them.
- Annotations never depend on the Bug being fetchable; they are removed only
  by the Maintainer.
