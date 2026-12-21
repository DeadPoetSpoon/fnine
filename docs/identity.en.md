# Family members and child controls — future design

[Home](../README.md) · [简体中文](identity.zh.md)

**Status: proposal, not implemented.** The current release has no authentication, member ownership, visibility controls, or storage encryption. Everyone who can reach the service shares the same library and records. This document describes a lightweight family-control design for a future release.

## Goal and scope

FNine should distinguish family members without becoming a general account-management system. A family installation has member profiles, a small set of roles, and a small set of visibility choices. The design supports different reading progress and personal notes while giving adults a way to keep selected books and notes away from child profiles.

This design protects members from one another inside a trusted family installation. It does not make stored content confidential from the server host, a compromised device, or someone using an already-unlocked session. HTTPS and a trusted private network remain deployment requirements.

## Family model

One FNine data directory represents one family. The family has three roles.

| Role | Capabilities |
| --- | --- |
| **Owner** | Creates the family, manages members, manages book visibility, and performs household administration. |
| **Adult** | Reads family and adult content, creates personal records, and reads adult-shared records. |
| **Child** | Reads family content, creates personal records, and cannot access adult content or manage the family. |

The Owner is the only default management role. A member profile contains a stable identifier, a display name, a role, and the information needed to protect its session. Display names identify records in the interface and are not authentication credentials.

## Sign-in and sessions

1. The first-run setup creates the family and its Owner profile.
2. The sign-in screen presents member profiles by display name.
3. Adult profiles require a PIN. Child profiles may enter without a PIN, while adult profiles remain protected from profile switching.
4. A successful sign-in receives a server session in an HttpOnly cookie. The session is locked again after inactivity and can be revoked by the Owner.
5. The design does not require usernames, password forms, member invitations, or a general-purpose group and permission editor.

The PIN is stored as a one-way verifier and is never written to logs or returned by an API. A lost adult PIN requires the Owner's explicit reset flow. Resetting a PIN grants access to that member profile but does not recover content from a deleted member.

## Ownership and visibility

Every book and personal record has an owner member. Each visible object uses one of three audiences.

| Audience | Who can view it |
| --- | --- |
| `family` | Every signed-in member. |
| `adults` | The Owner and Adult members. |
| `private` | Only the owner member. |

The default behavior is deliberately conservative.

- Uploaded books default to `adults`.
- Reading progress and finished status belong to the member who reads the book.
- Bookmarks, annotations, and thoughts default to `adults`.
- An owner may share a bookmark or annotation with `family` or `adults` when the parent book permits that audience.
- A child can create progress, bookmarks, and private notes for books the child can read.
- A child cannot upload books, change a book's audience, manage members, or change another member's records.
- A child never sees an `adults` book, including its title, cover, search result, recent-reading entry, download, or extracted text.
- A child item cannot make its parent book visible. A child item also cannot use an audience broader than the parent book.

Viewing a shared record is read-only. Each member saves their own progress and can create their own bookmark or annotation without replacing another member's record. A book's completion state is therefore a member reading state rather than a property of the shared book.

The Owner may delete a member, revoke that member's sessions, or transfer a book owned by that member. Deleting a member removes that member's progress, bookmarks, and annotations after an explicit confirmation. For owned books, the Owner must choose between transferring them to the Owner and deleting them with their files and derived data.

## Consistent access checks

Audience and ownership checks apply at every content entry point. The same policy covers web pages, search, recent-reading lists, cover images, downloads, extracted chapters, caches, REST endpoints, and MCP tools. Denying a book also denies its child records and any response data that could reveal the book's title, cover, filename, or selected text.

The server applies the checks before loading or serializing protected data. Client-side hiding is only a presentation feature and never supplies the authorization decision.

## Data migration

The current release has shared, unauthenticated data. An upgrade cannot silently assign that data to a random member or change its audience.

On the first start after the feature is introduced, the setup flow creates the Owner and asks the Owner to confirm the migration.

- Existing books and their files are assigned to the Owner.
- Existing progress, finished states, bookmarks, annotations, and thoughts are assigned to the Owner.
- Existing books receive an `adults` audience by default. The Owner can review and change each audience before finishing setup.
- Existing global finished flags become the Owner's reading state for the corresponding books.

The migration creates a backup before changing the data format and records which migration version has been applied. If the Owner cancels setup, the service remains locked until the migration decision is completed.

## Trust boundary and future privacy work

This proposal provides family-level access control on a trusted FNine host. The host administrator can inspect stored files, server memory, logs, and backups. A compromised browser or device can expose content available to its unlocked session. Revoking a session prevents future access through that session but cannot retract files already downloaded or copied.

Personal keys, client-side EPUB encryption, encrypted metadata, and offline recovery material may be designed as a separate future enhancement. They are not prerequisites for the member, child, or visibility model described here. Adding that stronger privacy model would require separate decisions for browser-side EPUB parsing, API and MCP behavior, key recovery, backups, and migration.

## Implementation checklist

Before implementation, define the member, book, progress, bookmark, annotation, session, and migration records; centralize audience checks; add the first-run migration flow; and test every web, REST, and MCP access path with Owner, Adult, and Child sessions. The current release remains unauthenticated until that implementation is complete.
