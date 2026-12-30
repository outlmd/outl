title:: Atlas/Architecture
type:: doc

- Offline first: every write lands locally, sync is a background concern #atlas/sync
- Retry policy for the sync worker
  - ```rust
    fn backoff(attempt: u32) -> Duration {
        let secs = 2u64.pow(attempt.min(6));
        Duration::from_secs(secs) + jitter()
    }
    ```
- Open question from [[@Priya Shah]]: do we need ==conflict banners== on small screens?
- Storage choice and its trade-offs live on [[Project Atlas]]
- Retry path after a write lands locally
  - ```mermaid
    flowchart LR
      Write[Write lands locally] --> Queue[Offline queue]
      Queue --> Worker[Worker]
      Worker --> Reach{Peer reachable?}
      Reach -->|yes| Push[Push the op log]
      Reach -->|no| Wait[Backoff and retry]
      Wait --> Worker
      Push --> Atlas[Project Atlas]:::internal-link
    ```
  - Draft, the arrow is still unfinished
    - ```mermaid
      flowchart LR
        Queue -->
      ```
