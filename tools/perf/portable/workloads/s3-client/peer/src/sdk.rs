use crate::Target;
use aws_credential_types::Credentials;
use aws_sdk_s3::config::{
    BehaviorVersion, Region, RequestChecksumCalculation, ResponseChecksumValidation,
};
use aws_sdk_s3::types::{ChecksumAlgorithm, CompletedMultipartUpload, CompletedPart};
use aws_sigv4::http_request::{
    PayloadChecksumKind, PercentEncodingMode, SignableBody, SignableRequest, SigningSettings,
    UriPathNormalizationMode, sign,
};
use aws_sigv4::sign::v4;
use aws_smithy_http_client::tls::{Provider, TlsContext, TrustStore, rustls_provider::CryptoMode};
use bytes::Bytes;
use std::time::SystemTime;

pub struct Client {
    client: aws_sdk_s3::Client,
    identity: aws_credential_types::Credentials,
    region: String,
    bucket: String,
    url: String,
}

impl crate::run::Client for Client {
    type Upload = String;
    type Part = CompletedPart;

    fn new(t: &Target) -> Self {
        let identity = Credentials::from_keys(&t.access_key, &t.secret_key, None);
        let mut roots = TrustStore::default();
        if let Some(pem) = &t.ca {
            roots = TrustStore::empty().with_pem_certificate(pem.clone());
        }
        let http = aws_smithy_http_client::Builder::new()
            .tls_provider(Provider::Rustls(CryptoMode::AwsLc))
            .tls_context(TlsContext::builder().with_trust_store(roots).build().unwrap())
            .build_https();
        let config = aws_sdk_s3::Config::builder()
            .behavior_version(BehaviorVersion::latest())
            .region(Region::new(t.region.clone()))
            .endpoint_url(&t.endpoint)
            .credentials_provider(identity.clone())
            .force_path_style(true)
            .request_checksum_calculation(RequestChecksumCalculation::WhenRequired)
            .response_checksum_validation(ResponseChecksumValidation::WhenRequired)
            .http_client(http)
            .build();
        Client {
            client: aws_sdk_s3::Client::from_conf(config),
            identity,
            region: t.region.clone(),
            bucket: t.bucket.clone(),
            url: format!("{}/{}", t.endpoint, t.bucket),
        }
    }

    fn sign(&self, key: &str) -> Vec<(String, String)> {
        let mut settings = SigningSettings::default();
        settings.percent_encoding_mode = PercentEncodingMode::Single;
        settings.payload_checksum_kind = PayloadChecksumKind::XAmzSha256;
        settings.uri_path_normalization_mode = UriPathNormalizationMode::Disabled;
        let identity = self.identity.clone().into();
        let params = v4::SigningParams::builder()
            .identity(&identity)
            .region(&self.region)
            .name("s3")
            .time(SystemTime::now())
            .settings(settings)
            .build()
            .unwrap()
            .into();
        let url = format!("{}/{key}", self.url);
        let request =
            SignableRequest::new("GET", &url, std::iter::empty(), SignableBody::UnsignedPayload)
                .unwrap();
        let (signed, _) = sign(request, &params).unwrap().into_parts();
        let (headers, _) = signed.into_parts();
        headers.iter().map(|h| (h.name().to_owned(), h.value().to_owned())).collect()
    }

    async fn get(&self, key: &str) -> Bytes {
        let got = self.client.get_object().bucket(&self.bucket).key(key).send().await.unwrap();
        got.body.collect().await.unwrap().into_bytes()
    }

    async fn range(&self, key: &str, lo: u64, hi: u64) -> Bytes {
        let request = self.client.get_object().bucket(&self.bucket).key(key);
        let got = request.range(format!("bytes={lo}-{}", hi - 1)).send().await.unwrap();
        got.body.collect().await.unwrap().into_bytes()
    }

    async fn put(&self, key: &str, body: Bytes) {
        self.client
            .put_object()
            .bucket(&self.bucket)
            .key(key)
            .checksum_algorithm(ChecksumAlgorithm::Crc32C)
            .body(body.into())
            .customize()
            .disable_payload_signing()
            .send()
            .await
            .unwrap();
    }

    async fn list(&self, prefix: &str, each: impl FnMut(&str, u64)) {
        let mut each = each;
        let mut pages = self
            .client
            .list_objects_v2()
            .bucket(&self.bucket)
            .prefix(format!("{prefix}/"))
            .into_paginator()
            .send();
        while let Some(page) = pages.try_next().await.unwrap() {
            for e in page.contents() {
                each(e.key().unwrap(), e.size().unwrap() as u64);
            }
        }
    }

    async fn create(&self, key: &str) -> String {
        let request = self.client.create_multipart_upload().bucket(&self.bucket).key(key);
        let made = request.checksum_algorithm(ChecksumAlgorithm::Crc32C).send().await.unwrap();
        made.upload_id.unwrap()
    }

    async fn part(&self, key: &str, upload: &String, n: usize, body: Bytes) -> CompletedPart {
        let done = self
            .client
            .upload_part()
            .bucket(&self.bucket)
            .key(key)
            .upload_id(upload)
            .part_number(n as i32 + 1)
            .checksum_algorithm(ChecksumAlgorithm::Crc32C)
            .body(body.into())
            .customize()
            .disable_payload_signing()
            .send()
            .await
            .unwrap();
        CompletedPart::builder()
            .part_number(n as i32 + 1)
            .set_e_tag(done.e_tag)
            .set_checksum_crc32_c(done.checksum_crc32_c)
            .build()
    }

    async fn complete(&self, key: &str, upload: String, parts: Vec<CompletedPart>) {
        let parts = CompletedMultipartUpload::builder().set_parts(Some(parts)).build();
        let request = self.client.complete_multipart_upload().bucket(&self.bucket).key(key);
        request.upload_id(upload).multipart_upload(parts).send().await.unwrap();
    }

    async fn abort(&self, key: &str, upload: String) {
        let request = self.client.abort_multipart_upload().bucket(&self.bucket).key(key);
        request.upload_id(upload).send().await.unwrap();
    }

    async fn delete(&self, key: &str) {
        self.client.delete_object().bucket(&self.bucket).key(key).send().await.unwrap();
    }
}
