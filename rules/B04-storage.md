# B04 — Storage

**Not built yet.** Details: [product plan §10](../docs/product-plan.md#attachments-on-s3-compatible-storage). The storage
trait goes in `crates/core`, attachments in `crates/attachments`.

## 1. Rules

- The bucket is private. Uploads and downloads pass through the app; never issue public or presigned URLs.
- Object keys are generated (`attachments/<uuid>`). The client's file name is metadata only.
- Any S3-compatible endpoint works: endpoint, region, bucket, credentials and path style are config.

## 2. Uploads

1. Check that the caller owns the conversation.
2. Enforce the size limit while streaming, detect the type from the content and compute the checksum.
3. Store the object, then record the row. A rejected file is never recorded, and its partial object is removed.

## 3. Downloads

- Allow the owner, or `ticket.view_all`.
- Send `Content-Disposition: attachment`, `X-Content-Type-Options: nosniff` and a restrictive CSP.

## 4. Clean-up

A maintenance job deletes objects never referenced by a message within the configured window, and objects past retention.

## 5. Tests

Services use a fake of the trait. The S3 client is tested against the [dev S3](A01-dev-environment.md#3-dev-services-and-ports),
with a unique key prefix per test. `local-s3` is never used in production.
