# Parse minitest files with Prism (parse only, never load) and print one JSON
# line per test: `def test_*`, `test "..." do`, `it "..." do` (Minitest::Spec),
# and templates that expand at runtime: define_method("test_...") and
# class_eval heredocs containing `def test_...`. Used by manifest.py.
# usage: ruby manifest_scan.rb ROOT RELFILE...
require "prism"
require "json"

def str_of(node)
  case node
  when Prism::StringNode, Prism::SymbolNode then node.unescaped
  when Prism::InterpolatedStringNode, Prism::InterpolatedSymbolNode
    # "a" \ "b" has only StringNode parts; real interpolation keeps its source.
    node.parts.map { |x| x.is_a?(Prism::StringNode) ? x.unescaped : x.location.slice }.join
  end
end

# Source lines (with line numbers) of a string literal, heredocs included;
# interpolations are kept as written, e.g. test_x_#{m}_y.
def lines_of(node)
  parts = node.is_a?(Prism::InterpolatedStringNode) ? node.parts : [node]
  return [] if parts.empty?
  first = parts[0].location.start_line
  parts.map { |x| x.location.slice }.join.lines.each_with_index.map { |l, i| [first + i, l] }
end

def row(out, file, line, kind, name, scope)
  out << { file: file, line: line, kind: kind, name: name, scope: scope }
end

def walk(node, file, scope, out)
  case node
  when Prism::ClassNode, Prism::ModuleNode
    scope += [node.constant_path.location.slice]
  when Prism::DefNode
    if node.receiver.nil? && node.name.to_s.start_with?("test_")
      row(out, file, node.location.start_line, "def", node.name.to_s, scope)
    end
  when Prism::CallNode
    args = node.arguments&.arguments || []
    blk = node.block.is_a?(Prism::BlockNode)
    s = args.empty? ? nil : str_of(args[0])
    if node.receiver.nil? && !args.empty?
      case node.name
      when :test then row(out, file, node.location.start_line, "test", s, scope) if blk && s
      when :it then row(out, file, node.location.start_line, "it", s, scope) if blk && s
      when :describe then scope += ["describe:" + (s || args[0].location.slice)] if blk
      when :define_method
        row(out, file, node.location.start_line, "define_method", s, scope) if s&.start_with?("test_")
      end
    end
    if %i[class_eval module_eval].include?(node.name) && !args.empty? && !blk
      lines_of(args[0]).each do |ln, l|
        m = l.match(/^\s*def (test_\S+)/)
        row(out, file, ln, "eval", m[1], scope) if m
      end
    end
  end
  node.compact_child_nodes.each { |c| walk(c, file, scope, out) }
end

root = ARGV.shift
ARGV.each do |rel|
  res = Prism.parse_file(File.join(root, rel))
  warn "#{rel}: #{res.errors.size} parse errors" unless res.errors.empty?
  out = []
  walk(res.value, rel, [], out)
  out.each { |t| puts JSON.generate(t) }
end
