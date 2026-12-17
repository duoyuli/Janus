#!/bin/bash
# Claude Code SessionStart hook, set in .claude/settings.json: what AGENTS.md's Project Doc Gate asks
# a session to read first, put into its context at the start, after /clear and after compaction,
# so the session does not spend its first turns loading the project-doc skill and reading the index.
# Whatever it prints goes into the session's context.
root="${CLAUDE_PROJECT_DIR:-$(git rev-parse --show-toplevel 2>/dev/null)}"
skill="$root/.agents/skills/project-doc"
index="$root/docs/index.md"
[ -f "$skill/SKILL.md" ] && [ -f "$index" ] || exit 0

echo "Project Doc Gate（AGENTS.md）：下面是 SessionStart hook 注入的 project-doc skill 和根索引，等于已经加载了 skill、读过了 docs/index.md，不用再读。skill 的目录是 ${skill}，它说的 <skill_dir> 就是这里。"
echo
echo "<project-doc-skill>"
# Without the YAML front matter: only the instructions.
awk 'NR==1 && /^---$/ {fm=1; next} fm && /^---$/ {fm=0; next} !fm' "$skill/SKILL.md"
echo "</project-doc-skill>"
echo
echo "<docs-index path=\"docs/index.md\">"
cat "$index"
echo "</docs-index>"
if [ -f "$root/docs/.project_doc_bootstrap.md" ]; then
  echo
  echo "<project-doc-bootstrap path=\"docs/.project_doc_bootstrap.md\">"
  cat "$root/docs/.project_doc_bootstrap.md"
  echo "</project-doc-bootstrap>"
fi
