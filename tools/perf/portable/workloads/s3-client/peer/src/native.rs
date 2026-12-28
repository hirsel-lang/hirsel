use crate::Target;
use bytes::Bytes;
use object_store::aws::{AmazonS3, AmazonS3Builder, AwsAuthorizer, AwsCredential, Checksum};
use object_store::client::{HttpRequest, HttpRequestBody};
use object_store::multipart::{MultipartStore, PartId};
use object_store::path::Path;
use object_store::{Certificate, ClientOptions, ObjectStore, ObjectStoreExt, PutPayload};

pub struct Client {
    store: AmazonS3,
    credential: AwsCredential,
    region: String,
    url: String,
}

impl crate::run::Client for Client {
    type Upload = String;
    type Part = PartId;

    fn new(t: &Target) -> Self {
        let mut options = ClientOptions::new().with_allow_http(true);
        if let Some(pem) = &t.ca {
            options = options
                .with_no_system_certificates(true)
                .with_root_certificate(Certificate::from_pem(pem).unwrap());
        }
        let store = AmazonS3Builder::new()
            .with_endpoint(&t.endpoint)
            .with_region(&t.region)
            .with_bucket_name(&t.bucket)
            .with_access_key_id(&t.access_key)
            .with_secret_access_key(&t.secret_key)
            .with_unsigned_payload(true)
            .with_checksum_algorithm(Checksum::CRC64NVME)
            .with_client_options(options)
            .build()
            .unwrap();
        Client {
            store,
            credential: AwsCredential {
                key_id: t.access_key.clone(),
                secret_key: t.secret_key.clone(),
                token: None,
            },
            region: t.region.clone(),
            url: format!("{}/{}", t.endpoint, t.bucket),
        }
    }

    fn sign(&self, key: &str) -> Vec<(String, String)> {
        let mut request: HttpRequest = http::Request::builder()
            .method("GET")
            .uri(format!("{}/{key}", self.url))
            .body(HttpRequestBody::empty())
            .unwrap();
        AwsAuthorizer::new(&self.credential, "s3", &self.region)
            .with_sign_payload(false)
            .try_authorize(&mut request, None)
            .unwrap();
        request
            .headers()
            .iter()
            .map(|(k, v)| (k.as_str().to_owned(), v.to_str().unwrap().to_owned()))
            .collect()
    }

    async fn get(&self, key: &str) -> Bytes {
        self.store.get(&Path::from(key)).await.unwrap().bytes().await.unwrap()
    }

    async fn range(&self, key: &str, lo: u64, hi: u64) -> Bytes {
        self.store.get_range(&Path::from(key), lo..hi).await.unwrap()
    }

    async fn put(&self, key: &str, body: Bytes) {
        self.store.put(&Path::from(key), PutPayload::from_bytes(body)).await.unwrap();
    }

    async fn list(&self, prefix: &str, each: impl FnMut(&str, u64)) {
        use futures_util::TryStreamExt;
        let mut each = each;
        let mut entries = self.store.list(Some(&Path::from(prefix)));
        while let Some(e) = entries.try_next().await.unwrap() {
            each(e.location.as_ref(), e.size);
        }
    }

    async fn create(&self, key: &str) -> String {
        self.store.create_multipart(&Path::from(key)).await.unwrap()
    }

    async fn part(&self, key: &str, upload: &String, n: usize, body: Bytes) -> PartId {
        self.store
            .put_part(&Path::from(key), upload, n, PutPayload::from_bytes(body))
            .await
            .unwrap()
    }

    async fn complete(&self, key: &str, upload: String, parts: Vec<PartId>) {
        self.store.complete_multipart(&Path::from(key), &upload, parts).await.unwrap();
    }

    async fn abort(&self, key: &str, upload: String) {
        self.store.abort_multipart(&Path::from(key), &upload).await.unwrap();
    }

    async fn delete(&self, key: &str) {
        self.store.delete(&Path::from(key)).await.unwrap();
    }
}
