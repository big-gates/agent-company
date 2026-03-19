// Infrastructure is an internal implementation detail of this binary crate.
pub(crate) mod anomaly_detector;
pub(crate) mod autonomy_audit;
pub(crate) mod bootstrap;
pub(crate) mod cli_provider;
pub(crate) mod config;
pub(crate) mod cost_tracker;
pub(crate) mod health_checker;
pub(crate) mod health_reporter;
pub(crate) mod graph_analysis;
pub(crate) mod http_provider;
pub(crate) mod learning_service;
pub(crate) mod migration;
pub(crate) mod observability;
pub(crate) mod project_service;
pub(crate) mod provider_factory;
pub(crate) mod routing_audit;
pub(crate) mod timeline_recorder;
