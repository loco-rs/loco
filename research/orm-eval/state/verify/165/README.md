# verify 165

- Tested tree: integration 0af645eec (14ce663f6 plus the w4_runner serialization). HEAD holds `git rev-parse HEAD` of the tested tree.
- Result: V0–V3 pass. V4 not run: ORM_PG_URL unset (setup), no tests executed. V5 not run.
- `verify.sh 165 --through V4` was started after a PostgreSQL restart without ORM_PG_URL exported, 21:01Z→21:31Z (verify-v0-v4.log). V4 stopped at "ORM_PG_URL is not set".
- The rerun on the same SHA is verify 166. The V5 parts now check ORM_PG_URL, DATABASE_URL, PostgreSQL, Redis and LOCO_ORM_KPI_APPS before they start.
