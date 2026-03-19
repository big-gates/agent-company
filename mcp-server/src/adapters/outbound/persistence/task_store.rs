use std::path::PathBuf;

use anyhow::{Context, Result};
use tokio::fs;
use tracing::warn;

use crate::domain::project::task::Task;

/// File-based persistence store for [`Task`] entities.
///
/// Storage layout:
/// ```text
/// {base_dir}/projects/{project-id}/departments/{dept-id}/tasks/{task-id}.json
/// ```
#[derive(Debug, Clone)]
pub struct TaskStore {
    base_dir: PathBuf,
}

impl TaskStore {
    pub fn new(base_dir: PathBuf) -> Self {
        Self { base_dir }
    }

    /// `{base_dir}/projects/{project_id}/departments/{dept_id}/tasks/`
    fn tasks_dir(&self, project_id: &str, dept_id: &str) -> PathBuf {
        self.base_dir
            .join("projects")
            .join(project_id)
            .join("departments")
            .join(dept_id)
            .join("tasks")
    }

    /// List all tasks in a department.
    pub async fn list_tasks(&self, project_id: &str, dept_id: &str) -> Result<Vec<Task>> {
        let dir = self.tasks_dir(project_id, dept_id);
        read_json_dir::<Task>(&dir).await
    }

    /// Read a single task by id.
    pub async fn get_task(
        &self,
        project_id: &str,
        dept_id: &str,
        task_id: &str,
    ) -> Result<Option<Task>> {
        let json_path = self
            .tasks_dir(project_id, dept_id)
            .join(format!("{task_id}.json"));
        if !json_path.exists() {
            return Ok(None);
        }
        let task = read_json::<Task>(&json_path)
            .await
            .with_context(|| format!("failed to read task {task_id}"))?;
        Ok(Some(task))
    }

    /// Write (create or overwrite) `{task_id}.json`.
    pub async fn save_task(&self, task: &Task) -> Result<()> {
        let dir = self.tasks_dir(&task.project_id, &task.department_id);
        fs::create_dir_all(&dir)
            .await
            .with_context(|| format!("failed to create tasks directory: {}", dir.display()))?;
        let json_path = dir.join(format!("{}.json", task.id));
        write_json(&json_path, task)
            .await
            .with_context(|| format!("failed to save task {}", task.id))?;
        Ok(())
    }

    /// Remove a task JSON file.
    pub async fn delete_task(&self, project_id: &str, dept_id: &str, task_id: &str) -> Result<()> {
        let json_path = self
            .tasks_dir(project_id, dept_id)
            .join(format!("{task_id}.json"));
        if json_path.exists() {
            fs::remove_file(&json_path)
                .await
                .with_context(|| format!("failed to delete task file: {}", json_path.display()))?;
        }
        Ok(())
    }

    /// List all tasks across all departments in a project.
    pub async fn list_all_project_tasks(&self, project_id: &str) -> Result<Vec<Task>> {
        let depts_dir = self
            .base_dir
            .join("projects")
            .join(project_id)
            .join("departments");
        if !depts_dir.exists() {
            return Ok(Vec::new());
        }

        let mut all_tasks = Vec::new();
        let mut entries = match fs::read_dir(&depts_dir).await {
            Ok(entries) => entries,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(e) => {
                return Err(e).with_context(|| {
                    format!("failed to read departments dir: {}", depts_dir.display())
                });
            }
        };

        while let Some(entry) = entries
            .next_entry()
            .await
            .with_context(|| "failed to iterate departments")?
        {
            let dept_path = entry.path();
            if !dept_path.is_dir() {
                continue;
            }
            let dept_id = match dept_path.file_name().and_then(|n| n.to_str()) {
                Some(name) => name.to_string(),
                None => continue,
            };
            let tasks = self.list_tasks(project_id, &dept_id).await?;
            all_tasks.extend(tasks);
        }

        Ok(all_tasks)
    }
}

// ---------------------------------------------------------------------------
// Internal helpers
// ---------------------------------------------------------------------------

async fn read_json<T: serde::de::DeserializeOwned>(path: &std::path::Path) -> Result<T> {
    let data = fs::read_to_string(path)
        .await
        .with_context(|| format!("failed to read file: {}", path.display()))?;
    let value = serde_json::from_str(&data)
        .with_context(|| format!("failed to parse JSON from: {}", path.display()))?;
    Ok(value)
}

async fn write_json<T: serde::Serialize>(path: &std::path::Path, value: &T) -> Result<()> {
    let json = serde_json::to_string_pretty(value)
        .with_context(|| format!("failed to serialize JSON for: {}", path.display()))?;
    fs::write(path, format!("{json}\n"))
        .await
        .with_context(|| format!("failed to write file: {}", path.display()))?;
    Ok(())
}

/// Read all JSON files in a directory, skipping malformed ones.
async fn read_json_dir<T: serde::de::DeserializeOwned>(dir: &std::path::Path) -> Result<Vec<T>> {
    if !dir.exists() {
        return Ok(Vec::new());
    }

    let mut items = Vec::new();
    let mut entries = match fs::read_dir(dir).await {
        Ok(entries) => entries,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => {
            return Err(e).with_context(|| format!("failed to read directory: {}", dir.display()));
        }
    };

    while let Some(entry) = entries
        .next_entry()
        .await
        .with_context(|| "failed to iterate directory")?
    {
        let path = entry.path();
        let is_json = path.extension().is_some_and(|ext| ext == "json");
        if !is_json {
            continue;
        }
        match read_json::<T>(&path).await {
            Ok(item) => items.push(item),
            Err(e) => {
                warn!("skipping malformed JSON file {}: {e:#}", path.display());
            }
        }
    }

    Ok(items)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::project::task::TaskStatus;
    use chrono::Utc;

    fn sample_task(project_id: &str, dept_id: &str, task_id: &str) -> Task {
        Task {
            id: task_id.to_string(),
            project_id: project_id.to_string(),
            department_id: dept_id.to_string(),
            proposal_id: None,
            assigned_agent_id: "agent-001".into(),
            title: format!("Task {task_id}"),
            description: "A test task".into(),
            status: TaskStatus::Queued,
            priority: Default::default(),
            result: None,
            created_at: Utc::now(),
            started_at: None,
            completed_at: None,
            retry_count: 0,
            max_retries: 0,
            retry_context: None,
            interactions: vec![],
            continuation_count: 0,
            tags: vec![],
            category: None,
            depends_on: vec![],
            blocked_reason: None,
            blocked_at: None,
            block_timeout_minutes: 60,
        }
    }

    #[tokio::test]
    async fn save_and_get_task() {
        let tmp = tempfile::tempdir().unwrap();
        let store = TaskStore::new(tmp.path().to_path_buf());
        let task = sample_task("p1", "d1", "t1");

        store.save_task(&task).await.unwrap();
        let loaded = store.get_task("p1", "d1", "t1").await.unwrap();
        assert!(loaded.is_some());
        assert_eq!(loaded.unwrap().title, "Task t1");
    }

    #[tokio::test]
    async fn list_tasks_empty() {
        let tmp = tempfile::tempdir().unwrap();
        let store = TaskStore::new(tmp.path().to_path_buf());
        let tasks = store.list_tasks("p1", "d1").await.unwrap();
        assert!(tasks.is_empty());
    }

    #[tokio::test]
    async fn list_tasks_multiple() {
        let tmp = tempfile::tempdir().unwrap();
        let store = TaskStore::new(tmp.path().to_path_buf());

        store
            .save_task(&sample_task("p1", "d1", "t1"))
            .await
            .unwrap();
        store
            .save_task(&sample_task("p1", "d1", "t2"))
            .await
            .unwrap();

        let tasks = store.list_tasks("p1", "d1").await.unwrap();
        assert_eq!(tasks.len(), 2);
    }

    #[tokio::test]
    async fn get_nonexistent_task() {
        let tmp = tempfile::tempdir().unwrap();
        let store = TaskStore::new(tmp.path().to_path_buf());
        let result = store.get_task("p1", "d1", "nope").await.unwrap();
        assert!(result.is_none());
    }

    #[tokio::test]
    async fn delete_task() {
        let tmp = tempfile::tempdir().unwrap();
        let store = TaskStore::new(tmp.path().to_path_buf());
        let task = sample_task("p1", "d1", "t1");

        store.save_task(&task).await.unwrap();
        assert!(store.get_task("p1", "d1", "t1").await.unwrap().is_some());

        store.delete_task("p1", "d1", "t1").await.unwrap();
        assert!(store.get_task("p1", "d1", "t1").await.unwrap().is_none());
    }

    #[tokio::test]
    async fn delete_nonexistent_is_noop() {
        let tmp = tempfile::tempdir().unwrap();
        let store = TaskStore::new(tmp.path().to_path_buf());
        store.delete_task("p1", "d1", "nope").await.unwrap();
    }

    #[tokio::test]
    async fn list_all_project_tasks_across_departments() {
        let tmp = tempfile::tempdir().unwrap();
        let store = TaskStore::new(tmp.path().to_path_buf());

        store
            .save_task(&sample_task("p1", "d1", "t1"))
            .await
            .unwrap();
        store
            .save_task(&sample_task("p1", "d1", "t2"))
            .await
            .unwrap();
        store
            .save_task(&sample_task("p1", "d2", "t3"))
            .await
            .unwrap();

        let all = store.list_all_project_tasks("p1").await.unwrap();
        assert_eq!(all.len(), 3);
    }

    #[tokio::test]
    async fn list_all_project_tasks_empty() {
        let tmp = tempfile::tempdir().unwrap();
        let store = TaskStore::new(tmp.path().to_path_buf());

        let all = store.list_all_project_tasks("nonexistent").await.unwrap();
        assert!(all.is_empty());
    }

    #[tokio::test]
    async fn save_overwrites_existing() {
        let tmp = tempfile::tempdir().unwrap();
        let store = TaskStore::new(tmp.path().to_path_buf());

        let mut task = sample_task("p1", "d1", "t1");
        store.save_task(&task).await.unwrap();

        task.title = "Updated Task".into();
        store.save_task(&task).await.unwrap();

        let loaded = store.get_task("p1", "d1", "t1").await.unwrap().unwrap();
        assert_eq!(loaded.title, "Updated Task");
    }
}
