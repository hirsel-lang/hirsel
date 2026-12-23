# Third-party notices

| Component | Use | Where | Source | License |
|---|---|---|---|---|
| AWS Signature Version 4 documentation | Signing and query-string authentication | `signing.hirsel` | [AWS](https://docs.aws.amazon.com/AmazonS3/latest/API/sigv4-query-string-auth.html) | Protocol facts |
| AWS Signature Version 4 Test Suite | Canonical requests, strings to sign, and Authorization field fixtures | `tests/signing.hirsel` | [botocore](https://github.com/boto/botocore/tree/68dc87f17df7e9645bd73eb81db04c4b956ec865/tests/unit/auth/aws4_testsuite) | [Apache-2.0](tests/LICENSE-AWS4-TESTSUITE). Copyright 2019 Amazon.com, Inc. or its affiliates. All Rights Reserved. |
| botocore signer unit tests | Three query and presigning cases | `tests/signing.hirsel` | [botocore](https://github.com/boto/botocore/blob/68dc87f17df7e9645bd73eb81db04c4b956ec865/tests/unit/auth/test_signers.py) | [Apache-2.0](tests/LICENSE-AWS4-TESTSUITE). Copyright 2012-2014 Amazon.com, Inc. or its affiliates. All Rights Reserved. |

Of the 34 aws4_testsuite groups, 27 exercise the authorization bytes and string to sign with an encoded URI, including both STS signing times. The obsolete folded field is refused. Six generic path normalization groups (get-relative, get-relative-relative, get-slash, get-slash-dot-slash, get-slash-pointless-dot, get-slashes) conflict with S3's literal key semantics in normalize-path.txt. The S3 consumer tests those keys without normalization.

`botocore_signer_cases` carries `test_query_string_params_in_urls`, `test_canonical_query_string` and `test_s3_sigv4_presign`. The other cases of `test_signers.py` do not apply:

- `TestHMACV1`, `TestSigV2`, `TestSigV3`, `TestS3SigV2Presign`, `TestS3SigV2Post` and `TestS3SigV4Post`: other signature versions and POST policies, which this package does not implement.
- `test_blocklist_*`, `test_*sha256*`, `test_payload_*`, `test_strips_*`, `test_resign_*`, `test_sigv4_without_date` and `test_thread_safe_timestamp`: botocore picks the headers, payload hash, host and clock from its request object. Here the caller passes each of them.
- `test_operation_params_*`, `test_request_params_not_duplicated_in_prepare`, `test_presign_with_spaces_in_param` and `test_presign_content_type_form_encoded_not_signed`: botocore moves request parameters and bodies into the query. Here the caller passes an encoded query.
- `test_presign_no_params` and `test_presign_where_body_is_json_*`: a presigned URL that signs a body hash. `presign` always signs `UNSIGNED-PAYLOAD`.
- `test_presign_with_empty_param_value`: a presigned POST. `test_query_string_params_in_urls` covers its parameter without a value.
- `test_collapse_multiple_spaces`, `test_trims_leading_trailing_spaces` and `test_presign_with_security_token`: already covered by `verify_canonical_equivalence` and `presigned_urls`.
- `test_signature_is_not_normalized`: the S3 package tests literal keys.
