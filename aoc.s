let data = Std::FS::get_file("test_input").read().trim()

let inst = ""
for c in data {
	if inst.contains(c) => break
	if c == "?" {
		continue
	}
	inst += c
}

println($"Instruction -> `{inst}`")
println($"Repeated -> `{inst * 3}`")
println($"To Fill  -> `{data}`")
