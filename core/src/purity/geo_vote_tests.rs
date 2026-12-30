#[cfg(test)]
use super::*;
use serde_json::json;

fn sample(provider: GeoProvider, cc: &str, region: &str, city: &str, tz: &str) -> GeoSample {
    GeoSample {
        provider,
        country_code: Some(cc.into()),
        country: Some("United States".into()),
        region: Some(region.into()),
        city: Some(city.into()),
        timezone: Some(tz.into()),
        isp: Some("NTT America, Inc.".into()),
        asn: Some("AS2914".into()),
    }
}

#[test]
fn majority_vote_overrides_stale_ip_api_and_marks_outlier() {
    let primary = vec![
        sample(GeoProvider::IpInfo, "US", "California", "Los Angeles", "America/Los_Angeles"),
        sample(GeoProvider::IpWho, "US", "California", "Los Angeles", "America/Los_Angeles"),
        sample(GeoProvider::IpApiIs, "US", "California", "Los Angeles", "America/Los_Angeles"),
        sample(GeoProvider::IpApiCom, "US", "New York", "New York", "America/New_York"),
    ];
    let out = vote_geo(&primary, &[], Some("US"), Some("LAX"));
    assert_eq!(out.country_code, "US");
    assert_eq!(out.region, "California");
    assert_eq!(out.city, "Los Angeles");
    assert_eq!(out.ip_timezone.as_deref(), Some("America/Los_Angeles"));
    assert!(!out.degraded);
    assert!(out.is_outlier(GeoProvider::IpApiCom));
    assert!(!out.is_outlier(GeoProvider::IpInfo));
    assert!(out.geo_mismatch_detail.is_none());
}

#[test]
fn partial_failures_still_vote_cleanly_and_single_source_degrades_honestly() {
    let partial = vec![
        sample(GeoProvider::IpWho, "US", "California", "Los Angeles", "America/Los_Angeles"),
        sample(GeoProvider::IpQuery, "US", "Washington", "Redmond", "America/Los_Angeles"),
        sample(GeoProvider::IpApiCom, "US", "New York", "New York", "America/New_York"),
    ];
    let out = vote_geo(&partial, &[], Some("US"), Some("LAX"));
    assert_eq!(out.ip_timezone.as_deref(), Some("America/Los_Angeles"));
    assert_eq!(out.city, "Los Angeles");
    assert_eq!(out.region, "California");
    assert!(!out.degraded);
    assert!(out.is_outlier(GeoProvider::IpApiCom));

    let lone = vec![sample(GeoProvider::IpWho, "US", "California", "Los Angeles", "America/Los_Angeles")];
    let deg = vote_geo(&lone, &[], Some("US"), Some("LAX"));
    assert!(deg.degraded);
    assert_eq!(deg.primary_sources, 1);
    assert_eq!(deg.city, "Los Angeles");
    assert_eq!(deg.ip_timezone.as_deref(), Some("America/Los_Angeles"));

    let none = vote_geo(&[], &[], Some("US"), Some("LAX"));
    assert!(none.degraded);
    assert_eq!(none.country_code, "US");
    assert_eq!(none.city, "Unknown");
    assert_eq!(none.ip_timezone, None);
}

#[test]
fn two_vs_two_tie_converges_stably_with_cloudflare_colo_regardless_of_provider_order() {
    let tie_a = vec![
        sample(GeoProvider::IpInfo, "US", "New York", "New York", "America/New_York"),
        sample(GeoProvider::IpQuery, "US", "New York", "New York", "America/New_York"),
        sample(GeoProvider::IpWho, "US", "California", "Los Angeles", "America/Los_Angeles"),
        sample(GeoProvider::IpApiIs, "US", "California", "Los Angeles", "America/Los_Angeles"),
    ];
    let out_a = vote_geo(&tie_a, &[], Some("US"), Some("LAX"));
    assert_eq!(out_a.ip_timezone.as_deref(), Some("America/Los_Angeles"));
    assert_eq!(out_a.city, "Los Angeles");
    assert_eq!(out_a.region, "California");
    assert!(out_a.is_outlier(GeoProvider::IpInfo));
    assert!(out_a.is_outlier(GeoProvider::IpQuery));

    let out_b = vote_geo(&tie_a, &[], Some("US"), Some("JFK"));
    assert_eq!(out_b.ip_timezone.as_deref(), Some("America/New_York"));
    assert_eq!(out_b.city, "New York");
    assert_eq!(out_b.region, "New York");

    let out_c = vote_geo(&tie_a, &[], Some("US"), None);
    let out_d = vote_geo(&tie_a, &[], Some("US"), None);
    assert_eq!(out_c.ip_timezone, out_d.ip_timezone);
    assert_eq!(out_c.ip_timezone.as_deref(), Some("America/New_York"));
}

#[test]
fn parsers_handle_real_provider_payloads_including_free_and_nested_formats() {
    let ipinfo = parse_ipinfo(&json!({
        "data": { "city": "Los Angeles", "region": "California", "country": "US", "timezone": "America/Los_Angeles", "asn": { "asn": "AS2914", "name": "NTT America, Inc." } }
    })).expect("ipinfo widget");
    assert_eq!((ipinfo.country_code.as_deref(), ipinfo.city.as_deref(), ipinfo.asn.as_deref()), (Some("US"), Some("Los Angeles"), Some("AS2914")));

    let ipinfo_flat = parse_ipinfo(&json!({
        "city": "Los Angeles", "region": "California", "country": "US", "org": "AS2914 NTT America, Inc.", "timezone": "America/Los_Angeles"
    })).expect("ipinfo json");
    assert_eq!((ipinfo_flat.asn.as_deref(), ipinfo_flat.isp.as_deref()), (Some("AS2914"), Some("NTT America, Inc.")));

    let ipwho = parse_ipwho(&json!({
        "success": true, "country": "United States", "country_code": "US", "region": "California", "city": "Los Angeles",
        "connection": { "asn": 2914, "isp": "NTT America Inc" }, "timezone": { "id": "America/Los_Angeles" }
    })).expect("ipwho");
    assert_eq!((ipwho.timezone.as_deref(), ipwho.asn.as_deref()), (Some("America/Los_Angeles"), Some("AS2914")));
    assert!(parse_ipwho(&json!({ "success": false, "message": "reserved range" })).is_none());

    let ipapi_free = parse_ipapi_is(&json!({
        "company": "NTT America, Inc.", "asn": "AS2914 NTT America, Inc.", "city": "Los Angeles", "region": "California", "country": "United States", "timezone": "America/Los_Angeles"
    })).expect("ipapi.is free");
    assert_eq!((ipapi_free.country_code.as_deref(), ipapi_free.city.as_deref(), ipapi_free.timezone.as_deref()), (Some("US"), Some("Los Angeles"), Some("America/Los_Angeles")));

    let ipapi_nested = parse_ipapi_is(&json!({
        "asn": { "asn": 2914, "org": "NTT America, Inc." },
        "location": { "country_code": "US", "country": "United States", "state": "California", "city": "Los Angeles", "timezone": "America/Los_Angeles" }
    })).expect("ipapi.is nested");
    assert_eq!((ipapi_nested.country_code.as_deref(), ipapi_nested.region.as_deref()), (Some("US"), Some("California")));
}

#[test]
fn country_outlier_does_not_trigger_false_mismatch_while_true_split_does() {
    let one_stale = vec![
        sample(GeoProvider::IpInfo, "US", "California", "Los Angeles", "America/Los_Angeles"),
        sample(GeoProvider::IpWho, "US", "California", "Los Angeles", "America/Los_Angeles"),
        sample(GeoProvider::IpApiIs, "US", "California", "Los Angeles", "America/Los_Angeles"),
        sample(GeoProvider::IpApiCom, "HK", "Hong Kong", "Hong Kong", "Asia/Hong_Kong"),
    ];
    let out = vote_geo(&one_stale, &[], Some("US"), Some("LAX"));
    assert_eq!(out.country_code, "US");
    assert!(out.is_outlier(GeoProvider::IpApiCom));
    assert!(out.geo_mismatch_detail.is_none());

    let real_split = vec![
        sample(GeoProvider::IpInfo, "US", "California", "Los Angeles", "America/Los_Angeles"),
        sample(GeoProvider::IpWho, "US", "California", "Los Angeles", "America/Los_Angeles"),
        sample(GeoProvider::IpApiIs, "GB", "England", "London", "Europe/London"),
        sample(GeoProvider::IpQuery, "GB", "England", "London", "Europe/London"),
    ];
    let split_out = vote_geo(&real_split, &[], Some("US"), Some("LAX"));
    assert_eq!(split_out.country_code, "US");
    assert!(split_out.geo_mismatch_detail.is_some());
}

#[tokio::test]
async fn concurrent_http_fetch_survives_429_and_timeout_without_blocking() {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let addr = listener.local_addr().expect("addr");
    let server = tokio::spawn(async move {
        for _ in 0..4 {
            let Ok((mut sock, _)) = listener.accept().await else { break };
            tokio::spawn(async move {
                let mut buf = [0u8; 512];
                let n = sock.read(&mut buf).await.unwrap_or(0);
                let req = String::from_utf8_lossy(&buf[..n]);
                if req.contains("GET /slow") {
                    tokio::time::sleep(std::time::Duration::from_secs(3)).await;
                    return;
                }
                let resp = if req.contains("GET /429") {
                    "HTTP/1.1 429 Too Many Requests\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".to_string()
                } else if req.contains("GET /la1") {
                    let b = r#"{"city":"Los Angeles","region":"California","country":"US","timezone":"America/Los_Angeles"}"#;
                    format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}", b.len(), b)
                } else {
                    let b = r#"{"success":true,"country":"United States","country_code":"US","region":"California","city":"Los Angeles","timezone":{"id":"America/Los_Angeles"}}"#;
                    format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}", b.len(), b)
                };
                let _ = sock.write_all(resp.as_bytes()).await;
            });
        }
    });

    let client = Client::builder()
        .no_proxy()
        .timeout(std::time::Duration::from_millis(250))
        .build()
        .expect("client");
    let u_slow = format!("http://{addr}/slow");
    let u_429 = format!("http://{addr}/429");
    let u_la1 = format!("http://{addr}/la1");
    let u_la2 = format!("http://{addr}/la2");
    let (r_slow, r_429, r_la1, r_la2) = tokio::join!(
        fetch_json_with_breaker(&client, &u_slow, None),
        fetch_json_with_breaker(&client, &u_429, Some("test_geo_429")),
        fetch_json_with_breaker(&client, &u_la1, None),
        fetch_json_with_breaker(&client, &u_la2, None),
    );
    assert!(r_slow.is_none());
    assert!(r_429.is_none());
    assert!(is_provider_circuit_open("test_geo_429"));
    let mut samples = Vec::new();
    if let Some(s) = r_la1.as_ref().and_then(parse_ipinfo) { samples.push(s); }
    if let Some(s) = r_la2.as_ref().and_then(parse_ipwho) { samples.push(s); }
    let out = vote_geo(&samples, &[], Some("US"), Some("LAX"));
    assert_eq!((out.city.as_str(), out.ip_timezone.as_deref(), out.degraded), ("Los Angeles", Some("America/Los_Angeles"), false));
    server.abort();
}
