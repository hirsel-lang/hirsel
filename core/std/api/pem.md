# Public PEM blocks

`pem.reader(take bundle)` owns the bytes. Repeated calls to
`pem.next(mut reader, max_der)` scan for blocks and return public labels
and their decoded bytes. The caller supplies the maximum decoded size
per block. Parsing accepts LF and CRLF, skips surrounding preamble and
checks matching boundaries and canonical Base64 digits, padding and
trailing bits. Errors leave the reader at its previous position.
`Ok(None)` means there is no further block.

The supported labels are CERTIFICATE, X509 CRL, CERTIFICATE REQUEST,
PKCS7, CMS, PUBLIC KEY, and ATTRIBUTE CERTIFICATE. The reader refuses
private-key and unknown labels before decoding payloads. Cryptographic
private keys use `Secret[Bytes]`. PEM handles the envelope and the caller checks
the payload for its intended use.

`pem.write(mut out, label, der, max_bytes)` appends a block with matching
boundaries, 64 Base64 columns and LF line endings. `max_bytes` bounds the
entire encoded block. A rejection or Capacity leaves the output unchanged.

`parse_any(bundle, max_der)` opens the first envelope with any nonempty
RFC 7468 label. It returns the label and the decoded bytes in an
`AnyBlock`. The two boundary labels must match byte for byte. The same
payload size and canonical Base64 checks apply. The result is `Ok(None)`
when there is no opening marker.
