def test_cli_commands_import():
    from src.cli.app import app
    from src.cli.commands.monitor import monitor

    assert callable(app)
    assert callable(monitor)


def test_sites_command_lists_the_catalogue():
    from typer.testing import CliRunner

    from src.cli import app

    result = CliRunner().invoke(app, ["sites", "--all"])
    assert result.exit_code == 0, result.output
    assert "alza" in result.output
    assert "nkon_nl" in result.output
    assert "status" in result.output


def test_cli_app_has_no_duplicate_local_imports():
    import ast
    from pathlib import Path

    tree = ast.parse((Path(__file__).resolve().parents[1] / "src/cli/app.py").read_text(encoding="utf-8"))
    module_names: set[str] = set()
    for node in tree.body:
        if isinstance(node, ast.Import):
            for alias in node.names:
                module_names.add(alias.asname or alias.name.split(".")[0])
        elif isinstance(node, ast.ImportFrom):
            for alias in node.names:
                module_names.add(alias.asname or alias.name)

    for node in ast.walk(tree):
        if not isinstance(node, (ast.FunctionDef, ast.AsyncFunctionDef)):
            continue
        for child in ast.walk(node):
            if isinstance(child, ast.Import):
                for alias in child.names:
                    name = alias.asname or alias.name.split(".")[0]
                    assert name not in module_names, f"redundant local import: {name}"
            elif isinstance(child, ast.ImportFrom):
                for alias in child.names:
                    name = alias.asname or alias.name
                    assert name not in module_names, f"redundant local import: {name}"
