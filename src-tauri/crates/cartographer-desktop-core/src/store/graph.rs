use super::{clamp_graph_limits, Store};
use crate::error::CoreResult;
use crate::models::{Cluster, ClusterEdgeCounts, GraphEdge, GraphNode, GraphSlice};
use rusqlite::{params, Connection};
use std::collections::HashMap;

fn cluster_name(path: &str) -> String {
    match path.find('/') {
        Some(index) => path[..index].to_string(),
        None => "(root)".to_string(),
    }
}

impl Store {
    pub fn graph_slice(
        &self,
        limit: usize,
        edge_limit: usize,
        repo_path: Option<&str>,
        path_prefix: Option<&str>,
    ) -> CoreResult<GraphSlice> {
        let (node_limit, edge_cap) = clamp_graph_limits(limit, edge_limit);
        let conn = self.connect()?;

        let total_files: i64 = conn.query_row(
            "SELECT COUNT(*) FROM files f \
             WHERE (?1 IS NULL OR f.repo_path = ?1) \
               AND (?2 IS NULL OR substr(f.path, 1, length(?2)) = ?2)",
            params![repo_path, path_prefix],
            |row| row.get(0),
        )?;

        let mut nodes = Vec::new();
        {
            let mut stmt = conn.prepare(
                "SELECT f.repo_path, f.path, COALESCE(f.load_bearing_score, 0), \
                        f.language, f.loc, \
                        (SELECT COUNT(DISTINCT i.source_path) FROM imports i \
                          WHERE i.repo_path = f.repo_path AND i.target_path = f.path) AS fan_in, \
                        (SELECT COUNT(DISTINCT i.target_path) FROM imports i \
                          WHERE i.repo_path = f.repo_path AND i.source_path = f.path) AS fan_out, \
                        f.churn_count, f.complexity, f.architectural_role, \
                        f.semantic_risk_score, f.is_test_file, f.framework, f.is_dead_code \
                 FROM files f \
                 WHERE (?1 IS NULL OR f.repo_path = ?1) \
                   AND (?2 IS NULL OR substr(f.path, 1, length(?2)) = ?2) \
                 ORDER BY COALESCE(f.load_bearing_score, 0) DESC, f.path ASC, f.repo_path ASC \
                 LIMIT ?3",
            )?;
            let rows =
                stmt.query_map(params![repo_path, path_prefix, node_limit as i64], |row| {
                    let repo: String = row.get(0)?;
                    let path: String = row.get(1)?;
                    Ok(GraphNode {
                        id: format!("{repo}:{path}"),
                        label: path,
                        score: row.get(2)?,
                        labels: vec!["File".to_string()],
                        repo_path: repo,
                        language: row.get(3)?,
                        loc: row.get(4)?,
                        fan_in: row.get(5)?,
                        fan_out: row.get(6)?,
                        churn: row.get(7)?,
                        complexity: row.get(8)?,
                        architectural_role: row.get(9)?,
                        semantic_risk_score: row.get(10)?,
                        is_test_file: row.get::<_, i64>(11)? != 0,
                        framework: row.get(12)?,
                        is_dead_code: row.get::<_, i64>(13)? != 0,
                    })
                })?;
            for row in rows {
                nodes.push(row?);
            }
        }

        conn.execute_batch(
            "CREATE TEMP TABLE IF NOT EXISTS selected_nodes (\
               repo_path TEXT NOT NULL, path TEXT NOT NULL, PRIMARY KEY (repo_path, path));\
             DELETE FROM selected_nodes;",
        )?;
        {
            let mut stmt = conn.prepare(
                "INSERT OR IGNORE INTO selected_nodes (repo_path, path) VALUES (?1, ?2)",
            )?;
            for node in &nodes {
                stmt.execute(params![node.repo_path, node.label])?;
            }
        }

        let total_edges: i64 = conn.query_row(
            "SELECT COUNT(*) FROM imports i \
             JOIN selected_nodes a ON a.repo_path = i.repo_path AND a.path = i.source_path \
             JOIN selected_nodes b ON b.repo_path = i.repo_path AND b.path = i.target_path",
            [],
            |row| row.get(0),
        )?;

        let mut edges = Vec::new();
        {
            let mut stmt = conn.prepare(
                "SELECT i.repo_path || ':' || i.source_path AS source, \
                        i.repo_path || ':' || i.target_path AS target \
                 FROM imports i \
                 JOIN selected_nodes a ON a.repo_path = i.repo_path AND a.path = i.source_path \
                 JOIN selected_nodes b ON b.repo_path = i.repo_path AND b.path = i.target_path \
                 ORDER BY source ASC, target ASC LIMIT ?1",
            )?;
            let rows = stmt.query_map(params![edge_cap as i64], |row| {
                Ok(GraphEdge {
                    source: row.get(0)?,
                    target: row.get(1)?,
                    edge_type: "IMPORTS".to_string(),
                })
            })?;
            for row in rows {
                edges.push(row?);
            }
        }
        conn.execute_batch("DROP TABLE IF EXISTS temp.selected_nodes;")?;

        let clusters = self.graph_clusters(&conn, repo_path)?;
        let truncated = total_files > nodes.len() as i64 || total_edges > edge_cap as i64;

        Ok(GraphSlice {
            nodes,
            edges,
            clusters,
            total_files,
            total_edges,
            truncated,
            node_limit,
            edge_limit: edge_cap,
        })
    }

    fn graph_clusters(
        &self,
        conn: &Connection,
        repo_path: Option<&str>,
    ) -> CoreResult<Vec<Cluster>> {
        let mut stmt = conn.prepare(
            "SELECT CASE WHEN instr(f.path, '/') > 0 \
                          THEN substr(f.path, 1, instr(f.path, '/') - 1) \
                          ELSE '(root)' END AS name, \
                    COUNT(*) AS files, \
                    CAST(COALESCE(ROUND(AVG(f.load_bearing_score), 2), 0) AS REAL) AS avg_score, \
                    COALESCE(MAX(f.load_bearing_score), 0) AS max_score \
             FROM files f WHERE (?1 IS NULL OR f.repo_path = ?1) \
             GROUP BY CASE WHEN instr(f.path, '/') > 0 \
                           THEN substr(f.path, 1, instr(f.path, '/') - 1) \
                           ELSE '(root)' END \
             ORDER BY max_score DESC, files DESC, name ASC LIMIT 25",
        )?;
        let rows = stmt.query_map(params![repo_path], |row| {
            Ok(Cluster {
                name: row.get(0)?,
                files: row.get(1)?,
                avg_score: row.get(2)?,
                max_score: row.get(3)?,
                cohesion: None,
                coupling: None,
                extraction_readiness: None,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    }

    /// Internal/external edge counts per top-level directory cluster.
    pub fn cluster_edge_counts(
        &self,
        repo_path: Option<&str>,
    ) -> CoreResult<HashMap<String, ClusterEdgeCounts>> {
        let conn = self.connect()?;
        let mut counts: HashMap<String, ClusterEdgeCounts> = HashMap::new();
        let mut file_cluster: HashMap<(String, String), String> = HashMap::new();
        {
            let mut stmt = conn.prepare(
                "SELECT repo_path, path FROM files WHERE (?1 IS NULL OR repo_path = ?1)",
            )?;
            let rows = stmt.query_map(params![repo_path], |row| {
                Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
            })?;
            for row in rows {
                let (repo, path) = row?;
                let cluster = cluster_name(&path);
                counts
                    .entry(cluster.clone())
                    .or_insert_with(|| ClusterEdgeCounts {
                        name: cluster.clone(),
                        internal_edges: 0,
                        external_in: 0,
                        external_out: 0,
                    });
                file_cluster.insert((repo, path), cluster);
            }
        }
        {
            let mut stmt = conn.prepare(
                "SELECT repo_path, source_path, target_path FROM imports \
                 WHERE (?1 IS NULL OR repo_path = ?1)",
            )?;
            let rows = stmt.query_map(params![repo_path], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                ))
            })?;
            for row in rows {
                let (repo, source, target) = row?;
                let Some(source_cluster) = file_cluster.get(&(repo.clone(), source)) else {
                    continue;
                };
                let Some(target_cluster) = file_cluster.get(&(repo, target)) else {
                    continue;
                };
                if source_cluster == target_cluster {
                    if let Some(entry) = counts.get_mut(source_cluster) {
                        entry.internal_edges += 1;
                    }
                } else {
                    if let Some(entry) = counts.get_mut(source_cluster) {
                        entry.external_out += 1;
                    }
                    if let Some(entry) = counts.get_mut(target_cluster) {
                        entry.external_in += 1;
                    }
                }
            }
        }
        Ok(counts)
    }
}
