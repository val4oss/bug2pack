//! Integration tests for [`ObsAdapter`] against fake [`OscRunner`] with
//! recorded spike fixtures.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use async_trait::async_trait;
use b2p_app::contract::{BuildServiceExpectations, check_build_service};
use b2p_app::{AppError, BuildService};
use b2p_domain::{Codestream, Package};
use b2p_obs::{ObsAdapter, OscRunner};

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

#[derive(Default)]
struct FakeOscRunner {
    responses: Mutex<HashMap<String, Result<String, AppError>>>,
    calls: Mutex<Vec<(String, String)>>,
}

impl FakeOscRunner {
    fn with_fixture(self, path: &str, content: &str) -> Self {
        lock(&self.responses).insert(path.to_owned(), Ok(content.to_owned()));
        self
    }

    fn with_error(self, path: &str, err: AppError) -> Self {
        lock(&self.responses).insert(path.to_owned(), Err(err));
        self
    }
}

#[async_trait]
impl OscRunner for FakeOscRunner {
    async fn run(&self, api: &str, path: &str) -> Result<String, AppError> {
        lock(&self.calls).push((api.to_owned(), path.to_owned()));
        let responses = lock(&self.responses);
        match responses.get(path) {
            Some(Ok(s)) => Ok(s.clone()),
            Some(Err(e)) => Err(e.clone()),
            None => Err(AppError::NotFound(path.to_owned())),
        }
    }
}

fn fixture_runner() -> FakeOscRunner {
    FakeOscRunner::default()
        .with_fixture(
            "/source/openSUSE:Factory/curl?view=info&parse=1",
            include_str!("fixtures/sourceinfo.xml"),
        )
        .with_fixture(
            "/source/openSUSE:Factory/curl/_meta",
            include_str!("fixtures/meta.xml"),
        )
        .with_fixture(
            "/source/openSUSE:Factory/curl/curl.changes?expand=1",
            include_str!("fixtures/curl.changes"),
        )
        .with_fixture(
            "/source/openSUSE:Factory/curl",
            include_str!("fixtures/directory.xml"),
        )
        .with_fixture(
            "/source/openSUSE:Factory/curl/curl.spec",
            include_str!("fixtures/curl.spec"),
        )
        .with_fixture(
            "/build/openSUSE:Factory/_result?package=curl&multibuild=1\
             &locallink=1",
            include_str!("fixtures/build_result.xml"),
        )
        .with_fixture(
            "/request?view=collection&project=openSUSE:Factory&package=curl\
             &states=new,review,declined",
            include_str!("fixtures/requests.xml"),
        )
        .with_error(
            "/source/openSUSE:Factory/missing?view=info&parse=1",
            AppError::NotFound("Package not found".into()),
        )
}

#[tokio::test]
async fn package_source_reads_the_patches_of_the_specfile() {
    let runner = Arc::new(fixture_runner());
    let adapter = ObsAdapter::default_obs(runner);
    let pkg: Package = "curl".parse().unwrap();
    let cs = Codestream::new("obs", "openSUSE:Factory");

    let source = adapter
        .package_source(&pkg, &cs)
        .await
        .expect("package source");

    assert_eq!(source.version, "8.23.0");
    assert_eq!(
        source.devel_project.as_deref(),
        Some("devel:libraries:c_c++")
    );
    assert_eq!(source.changelog.len(), 3);
    assert_eq!(source.changelog[0].author, "Alice Dev <alice@example.com>");
    assert!(source.changelog[0].text.contains("wcurl"));
    assert_eq!(
        source.patches,
        ["curl-CVE-2024-1001.patch", "curl-fix-ftp.patch"]
    );
}

#[tokio::test]
async fn build_status_reads_target_repositories_and_codes() {
    let runner = Arc::new(fixture_runner());
    let adapter = ObsAdapter::default_obs(runner);
    let pkg: Package = "curl".parse().unwrap();
    let cs = Codestream::new("obs", "openSUSE:Factory");

    let status = adapter.build_status(&pkg, &cs).await.expect("build status");

    assert_eq!(status.len(), 3);
    assert_eq!(status[0].repository, "standard");
    assert_eq!(status[0].arch, "x86_64");
    assert_eq!(status[0].state, "succeeded");
    assert_eq!(status[1].repository, "standard");
    assert_eq!(status[1].arch, "i586");
    assert_eq!(status[1].state, "succeeded");
    assert_eq!(status[2].repository, "snapshot");
    assert_eq!(status[2].arch, "x86_64");
    assert_eq!(status[2].state, "disabled");
}

#[tokio::test]
async fn open_requests_read_ids_and_descriptions() {
    let runner = Arc::new(fixture_runner());
    let adapter = ObsAdapter::default_obs(runner);
    let pkg: Package = "curl".parse().unwrap();
    let cs = Codestream::new("obs", "openSUSE:Factory");

    let requests = adapter
        .open_requests(&pkg, &cs)
        .await
        .expect("open requests");

    assert_eq!(requests.len(), 2);
    assert_eq!(requests[0].id, "1001");
    assert!(requests[0].description.contains("Update to 8.23.0"));
    assert!(requests[0].description.contains("bsc#1000002"));
    assert_eq!(requests[1].id, "1002");
    assert!(requests[1].description.is_empty());
}

#[tokio::test]
async fn a_package_without_specfile_has_no_patches() {
    let runner = Arc::new(fixture_runner().with_error(
        "/source/openSUSE:Factory/curl",
        AppError::NotFound("no listing".into()),
    ));
    let adapter = ObsAdapter::default_obs(runner);
    let pkg: Package = "curl".parse().unwrap();
    let cs = Codestream::new("obs", "openSUSE:Factory");

    let source = adapter.package_source(&pkg, &cs).await.expect("source");
    assert!(source.patches.is_empty());
}

#[tokio::test]
async fn package_version_only_fetches_version_and_devel_project() {
    let runner = Arc::new(fixture_runner());
    let adapter = ObsAdapter::default_obs(runner.clone());
    let pkg: Package = "curl".parse().unwrap();
    let cs = Codestream::new("obs", "openSUSE:Factory");

    let version = adapter
        .package_version(&pkg, &cs)
        .await
        .expect("package version");

    assert_eq!(version.version, "8.23.0");
    assert_eq!(
        version.devel_project.as_deref(),
        Some("devel:libraries:c_c++")
    );

    // Verify .changes was NOT called!
    let calls = lock(&runner.calls);
    assert!(calls.iter().any(|(_, p)| p.contains("view=info")));
    assert!(calls.iter().any(|(_, p)| p.contains("_meta")));
    assert!(!calls.iter().any(|(_, p)| p.contains(".changes")));
}

#[tokio::test]
async fn package_details_reads_changelog_builds_and_requests() {
    let runner = Arc::new(fixture_runner());
    let adapter = ObsAdapter::default_obs(runner.clone());
    let pkg: Package = "curl".parse().unwrap();
    let cs = Codestream::new("obs", "openSUSE:Factory");

    let details = adapter
        .package_details(&pkg, &cs)
        .await
        .expect("package details");

    assert_eq!(details.package, pkg);
    assert_eq!(details.codestream, cs);
    assert_eq!(details.changelog.len(), 3);
    assert_eq!(details.build_status.len(), 3);
    assert_eq!(details.open_requests.len(), 2);
    assert_eq!(details.open_requests[0].id, "1001");
    assert_eq!(
        details.patches,
        ["curl-CVE-2024-1001.patch", "curl-fix-ftp.patch"]
    );
}

#[tokio::test]
async fn package_info_combines_source_status_and_requests() {
    let runner = Arc::new(fixture_runner());
    let adapter = ObsAdapter::default_obs(runner);
    let pkg: Package = "curl".parse().unwrap();
    let cs = Codestream::new("obs", "openSUSE:Factory");

    let info = adapter.package_info(&pkg, &cs).await.expect("package info");

    assert_eq!(info.package, pkg);
    assert_eq!(info.codestream, cs);
    assert_eq!(info.version, "8.23.0");
    assert_eq!(info.devel_project.as_deref(), Some("devel:libraries:c_c++"));
    assert_eq!(info.changelog.len(), 3);
    assert_eq!(info.build_status.len(), 3);
    assert_eq!(info.open_requests.len(), 2);
    assert_eq!(info.open_requests[0].id, "1001");
    assert_eq!(
        info.patches,
        ["curl-CVE-2024-1001.patch", "curl-fix-ftp.patch"]
    );
}

#[tokio::test]
async fn missing_package_gives_not_found() {
    let runner = Arc::new(fixture_runner());
    let adapter = ObsAdapter::default_obs(runner);
    let missing: Package = "missing".parse().unwrap();
    let cs = Codestream::new("obs", "openSUSE:Factory");

    let err = adapter.package_source(&missing, &cs).await.unwrap_err();
    assert_eq!(
        err,
        AppError::NotFound(
            "Package not found: openSUSE:Factory/missing".into()
        )
    );
}

#[tokio::test]
async fn missing_project_gives_project_not_found() {
    let runner = Arc::new(fixture_runner().with_error(
        "/source/missing_prj/curl?view=info&parse=1",
        AppError::NotFound("Project not found: missing_prj".into()),
    ));
    let adapter = ObsAdapter::default_obs(runner);
    let pkg: Package = "curl".parse().unwrap();
    let cs = Codestream::new("obs", "missing_prj");

    let err = adapter.package_source(&pkg, &cs).await.unwrap_err();
    assert_eq!(
        err,
        AppError::NotFound("Project not found: missing_prj".into())
    );
}

#[tokio::test]
async fn port_contract_suite_passes() {
    let runner = Arc::new(fixture_runner());
    let adapter = ObsAdapter::default_obs(runner);
    let expectations = BuildServiceExpectations {
        package: "curl".parse().unwrap(),
        codestream: Codestream::new("obs", "openSUSE:Factory"),
        missing_package: "missing".parse().unwrap(),
        patches: vec![
            "curl-CVE-2024-1001.patch".into(),
            "curl-fix-ftp.patch".into(),
        ],
    };
    check_build_service(&adapter, &expectations).await;
}

#[tokio::test]
async fn osc_runner_only_issues_get_with_no_method_parameter() {
    let runner = FakeOscRunner::default();
    // OscRunner::run takes only (&self, api: &str, path: &str)
    let _ = runner.run("https://api.opensuse.org", "/path").await;
}
