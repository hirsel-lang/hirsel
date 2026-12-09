use hirsel_rt_host::os_tls::cache_checks;

#[test]
fn unwrap_lru_cap_zero_never_inserts() {
    cache_checks::check_unwrap_lru_cap_zero();
}

#[test]
fn unwrap_lru_shared_identity_refcount() {
    cache_checks::check_unwrap_lru_shared_identity_refcount();
}

#[test]
fn server_alpn_config_cap_boundaries() {
    cache_checks::check_server_alpn_config_cap();
}

#[test]
fn tls_cache_budget_boundaries() {
    cache_checks::check_budget_boundaries();
}

#[test]
fn unwrap_lru_borrowed_lookup_key() {
    cache_checks::check_unwrap_lru_borrowed_lookup_key();
}

#[test]
fn unwrap_lru_differential_oracle() {
    cache_checks::check_unwrap_lru_differential_oracle();
}
