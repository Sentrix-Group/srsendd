# Testing

## Phase 1 end-to-end tests

None exist yet. `crates/srsendd-e2e` holds a placeholder.

1. No byte is written to disk before `Accept`.
2. Path traversal, absolute paths, right-to-left override and control characters
   in names are rejected.
3. A corrupted chunk in the middle of a partial file is caught on resume.
4. An `Offer` claiming 4 billion items is rejected before allocation.
5. An unknown message variant is rejected cleanly.
6. Relay QAD packets are ignored without log spam.
7. Child processes are killed when a test ends.
