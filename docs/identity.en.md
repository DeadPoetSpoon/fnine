# Personal keys and private content — future design

[Home](../README.md) · [简体中文](identity.zh.md)

**Status: proposal, not implemented.** The current release has no authentication, per-member ownership, public/private controls, or storage encryption. Existing data is shared and plaintext. This document records the intended direction; it is not a cryptographic implementation specification or a security guarantee for the current release.

## Goal and trust boundary

Keep the family bookshelf simple: one personal key to sign in, with a nickname for display and no username/password form. Each member owns their records. Public means visible to **all authenticated members**, not anonymous Internet access or a recipient-specific sharing list.

Private content should be unreadable from a direct inspection of server storage, even by the host administrator. The browser and Edge PWA decrypt it locally. This design **trusts the JavaScript delivered by the server**: an administrator who actively modifies that code can steal entered keys or decrypted content. It does not protect against that attacker, a compromised member device, or a person using an already-unlocked session.

HTTPS and Tailscale remain useful transport and network controls. Neither replaces application identity or client-side encryption.

## Enrollment, login, and recovery

1. An administrator creates a member invitation. The first administrator's bootstrap process will be specified before implementation.
2. The member opens trusted client code and generates a cryptographically random personal key on their own device. The administrator never generates or receives the member's secret.
3. The client derives separate identity-signing and encryption keys with explicit domain separation. It registers only the identity public key with the server. A public identifier can be derived from the identity key, so login still requires only the personal key.
4. To sign in, the client signs a fresh, short-lived, single-use server challenge bound to the intended service and login attempt. The server verifies the signature and issues a revocable session. The complete personal key is never sent as a password or an API bearer token.
5. The member saves an offline recovery file or recovery code containing the material needed to recover the same identity and decrypt their private content. Recovery material is as sensitive as the personal key; an ordinary server-data backup alone is insufficient.

Administrators can revoke identities, invitations, and sessions and can remove ciphertext. Revocation prevents future authorized access; it cannot erase downloaded copies or recover secrets. Administrators cannot reset a personal key to decrypt old content. If the personal key and recovery material are both lost, private content cannot be recovered. Key rotation, recovery UX, session policy, and authenticated API/MCP credentials require a separate implementation design.

## Ownership and visibility

| Content | Default / allowed visibility | Who can modify or delete |
| --- | --- | --- |
| Books, annotations, bookmarks, reading progress | Public to all signed-in members by default; owner may make private | Owner; administrators may remove server data for operational reasons, without decrypting private content |
| Reading preferences | Always private | Owner |
| Personal keys, recovery material, session and API credentials | Never public | Managed by their holder; administrators may revoke server-side authorization |

Public access is read-only. Another member can save their own progress, bookmarks, or annotations without replacing the author's records. Finished status belongs to the member's reading record rather than the shared book. Nicknames are display labels, not authentication credentials.

Every content request must enforce ownership and visibility, including cover images, downloads, search results, REST, MCP, caches, and indirect links. A private parent book limits access to its children: a public annotation, bookmark, or progress entry must not reveal that book, its title, or an excerpt. Making a book public later must make any child visibility changes explicit to the owner.

## Encryption and public content

- Only private content uses client-side end-to-end encryption. Encrypt the EPUB, cover, title/author/filename metadata, and private reading records, not just annotation text. Reading preferences also remain private.
- Use authenticated encryption and mature, reviewed libraries. A possible envelope design uses independent content keys wrapped to the owner's encryption key; exact algorithms, key derivation, formats, nonces, rotation, and compatibility are deferred to the implementation specification.
- The server can still observe operational metadata such as ciphertext sizes, object identifiers, access timing, and traffic. Do not describe this as metadata-free storage.
- Private EPUBs must be parsed and read on the client; the existing server-side EPUB parser must not receive their plaintext. A login session grants authorization but does not mean that the server has a decryption key.
- Public content remains server-readable and can use the current EPUB parser and server-side MCP operations. The administrator can read it as an authenticated member. Public is not confidential from the host.
- Server-side MCP must not decrypt private books or records. Future private-content integration needs a trusted client that explicitly decrypts and supplies the requested content; it must not silently weaken privacy.

## Changing visibility and handling stored copies

Making private content public requires confirmation that all authenticated members will be able to read it. The client decrypts and publishes the selected content, with parent/child visibility handled explicitly.

Making public content private encrypts subsequent storage and removes online plaintext originals and derivatives where possible, including covers, extracted text, temporary uploads, and caches. It cannot retract prior downloads, a member's copies, external tools' output, or plaintext in old backups. Deleting a file does not guarantee physical erasure on storage devices. Public-to-private must not be described as retroactive secrecy.

An implementation must audit temporary files, thumbnails, logs, errors, browser persistence, caches, import/deletion journals, migrations, and backups for plaintext leaks. Private content and keys must never enter server logs or plaintext backups. A backup containing encrypted private data remains dependent on the member's separately held recovery material.

## Before implementation

Create a dedicated implementation plan covering browser-side EPUB reading, reviewed cryptographic components, invitations/bootstrap, recovery and key rotation, API/MCP identity, permission checks, and migration. Assign existing shared data to an explicitly chosen owner; do not silently encrypt or change visibility during an upgrade. Test access paths and key-loss/revocation behavior as well as encryption correctness. None of these changes are included in the branding/documentation update.
