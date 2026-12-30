// Stable, address-free measurements of one saved program. Never execute the input.
//@category GameFormat
import ghidra.app.util.headless.HeadlessScript;
import ghidra.app.decompiler.DecompInterface;
import ghidra.program.model.address.Address;
import ghidra.program.model.listing.*;
import ghidra.program.model.pcode.PcodeOp;
import java.io.FileOutputStream;
import java.nio.file.*;
import java.nio.charset.StandardCharsets;
import java.security.MessageDigest;
import java.util.*;

public class WalkGame extends HeadlessScript {
    private final ArrayList<Function> entries = new ArrayList<>();
    private final Map<Address,Integer> ids = new HashMap<>();
    private final DecompInterface decompiler = new DecompInterface();
    private static final int BATCH = 128;

    private String inventory() throws Exception {
        var fm = currentProgram.getFunctionManager();
        fm.getFunctions(true).forEachRemaining(entries::add);
        int internal = entries.size();
        fm.getExternalFunctions().forEachRemaining(entries::add);
        int total = fm.getFunctionCount();
        if (total != entries.size() || total == 0) throw new IllegalStateException("Incomplete inventory");
        var digest = MessageDigest.getInstance("SHA-256");
        for (Function f : entries) {
            monitor.checkCancelled();
            if (ids.put(f.getEntryPoint(), ids.size()+1) != null) throw new IllegalStateException("Duplicate function");
            String key = f.getEntryPoint()+"|"+f.getBody().getNumAddresses()+"|"+f.isExternal()+"\n";
            digest.update(key.getBytes(StandardCharsets.UTF_8));
        }
        return total+","+internal+","+currentProgram.getExecutableSHA256().toLowerCase(Locale.ROOT)+","+HexFormat.of().formatHex(digest.digest());
    }

    // Return a diagnostic separately from structural coverage. A timeout is not a zero-op function.
    private int profile(Function f, long[] a, int seconds) throws Exception {
        if (f.isExternal()) return 1;
        var result = decompiler.decompileFunction(f, seconds, monitor);
        monitor.checkCancelled();
        if (result == null || result.getHighFunction() == null) return result != null && result.isTimedOut() ? 3 : 4;
        var ops = result.getHighFunction().getPcodeOps();
        while (ops.hasNext()) count(ops.next(),a);
        return 0;
    }

    private void count(PcodeOp op, long[] a) {
        a[10]++;
        switch(op.getOpcode()) {
            case PcodeOp.LOAD -> { a[11]++; a[12]+=op.getOutput().getSize(); }
            case PcodeOp.STORE -> { a[13]++; a[14]+=op.getInput(2).getSize(); }
            case PcodeOp.CBRANCH -> a[15]++;
            case PcodeOp.CALL -> a[16]++;
            case PcodeOp.CALLIND -> a[17]++;
            case PcodeOp.RETURN -> a[18]++;
            case PcodeOp.FLOAT_ADD -> a[19]++;
            case PcodeOp.FLOAT_SUB -> a[20]++;
            case PcodeOp.FLOAT_MULT -> a[21]++;
            case PcodeOp.FLOAT_DIV -> a[22]++;
            case PcodeOp.FLOAT_SQRT -> a[23]++;
            case PcodeOp.FLOAT_EQUAL, PcodeOp.FLOAT_NOTEQUAL, PcodeOp.FLOAT_LESS, PcodeOp.FLOAT_LESSEQUAL -> a[24]++;
            case PcodeOp.INT_ADD, PcodeOp.INT_SUB, PcodeOp.INT_MULT, PcodeOp.INT_DIV, PcodeOp.INT_SDIV, PcodeOp.INT_REM, PcodeOp.INT_SREM -> a[25]++;
            case PcodeOp.INT_EQUAL, PcodeOp.INT_NOTEQUAL, PcodeOp.INT_LESS, PcodeOp.INT_LESSEQUAL, PcodeOp.INT_SLESS, PcodeOp.INT_SLESSEQUAL -> a[26]++;
            case PcodeOp.INT_XOR, PcodeOp.INT_AND, PcodeOp.INT_OR, PcodeOp.INT_LEFT, PcodeOp.INT_RIGHT, PcodeOp.INT_SRIGHT -> a[27]++;
            case PcodeOp.MULTIEQUAL -> a[28]++;
            case PcodeOp.CAST -> a[29]++;
        }
    }

    // Only timeouts warrant another decompiler attempt. Never mix the two P-code levels.
    private void supplement(Path dir, Path requested, String key) throws Exception {
        int completed = 0;
        for (String line : Files.readAllLines(requested)) {
            String[] parts = line.split(",");
            int id = Integer.parseInt(parts[0]);
            Function f = entries.get(id-1);
            long[] a = new long[30];
            boolean recovered = parts[1].equals("3") && profile(f,a,30)==0;
            if (!recovered) {
                var instructions = currentProgram.getListing().getInstructions(f.getBody(),true);
                while (instructions.hasNext()) {
                    monitor.checkCancelled();
                    for (PcodeOp op : instructions.next().getPcode()) count(op,a);
                }
            }
            var row = new StringBuilder("extra1,"+key+"\n").append(id).append(recovered?",0":",1");
            for (int j=10;j<a.length;j++) row.append(',').append(a[j]);
            publish(dir,id-1,row.append('\n'));
            completed++;
        }
        println("WALK_EXTRA="+completed);
    }

    private void measure(int i, StringBuilder rows) throws Exception {
        Function f = entries.get(i);
        long[] a = new long[30];
        a[0] = i+1;
        a[1] = f.isExternal() ? 2 : f.isThunk() ? 1 : 0;
        Set<Integer> targets = new TreeSet<>();
        if (!f.isExternal()) {
            a[2] = f.getBody().getNumAddresses();
            var it = currentProgram.getListing().getInstructions(f.getBody(),true);
            while (it.hasNext()) {
                var ins = it.next();
                a[3]++;
                a[4] += ins.getLength();
                var flow = ins.getFlowType();
                if (flow.isConditional() && flow.isJump()) a[5]++;
                if (flow.isCall()) {
                    if (flow.isComputed()) a[7]++;
                    else {
                        a[6]++;
                        for (Address dest: ins.getFlows()) {
                            Integer id = ids.get(dest);
                            if (id != null) targets.add(id);
                        }
                    }
                }
                if (flow.isTerminal()) a[8]++;
            }
        }
        a[9] = !f.isExternal() && a[3]==0 ? 2 : profile(f,a, a[2] >= 8192 ? 12 : 3);
        for (long value: a) rows.append(value).append(',');
        var join = new StringJoiner(" ");
        for (int dest: targets) join.add(Integer.toString(dest));
        rows.append(join).append('\n');
    }

    private void publish(Path dir, int start, StringBuilder rows) throws Exception {
        byte[] bytes = rows.toString().getBytes(StandardCharsets.US_ASCII);
        String hash = HexFormat.of().formatHex(MessageDigest.getInstance("SHA-256").digest(bytes));
        Path temp = Files.createTempFile(dir,".pending-", ".tmp");
        try (var out = new FileOutputStream(temp.toFile())) {
            out.write(bytes);
            out.getFD().sync();
        }
        // Link publishes the entire flushed file without replacing an earlier checkpoint.
        Files.createLink(dir.resolve(String.format(Locale.ROOT,"%08d-%s.csv",start+1,hash)),temp);
        Files.delete(temp);
    }

    private static class Access {
        final Set<Integer> readers = new TreeSet<>(), writers = new TreeSet<>();
    }

    // Aggregate instruction families and direct references to writable storage. Only a
    // single observed writer and a small set of readers qualify for a candidate edge.
    private void flow(Path file) throws Exception {
        var access = new TreeMap<Address,Access>();
        var lines = new ArrayList<String>();
        var listing = currentProgram.getListing();
        var memory = currentProgram.getMemory();
        int id = 0;
        var vector = java.util.regex.Pattern.compile("V?(?:ADD|SUB|MUL|DIV|SQRT|MAX|MIN|MOV|XOR|AND|OR|SHUF|UNPCKH|UNPCKL)(?:PS|PD|APS|UPS|APD|UPD)");
        for (Function f : entries) {
            monitor.checkCancelled();
            id++;
            int back=0, switches=0, compare=0, move=0, packed=0, count=0, read=0, write=0;
            if (!f.isExternal()) {
                var body=f.getBody();
                var insns=listing.getInstructions(body,true);
                while (insns.hasNext()) {
                    if ((count++ & 4095)==0) monitor.checkCancelled();
                    var ins=insns.next();
                    String op=ins.getMnemonicString().toUpperCase(Locale.ROOT);
                    if (op.startsWith("CMP") || op.equals("TEST")) compare++;
                    if (op.startsWith("MOV") || op.startsWith("VMOV")) move++;
                    if (vector.matcher(op).matches()) packed++;
                    var type=ins.getFlowType();
                    if (type.isJump()) {
                        if (type.isComputed()) switches++;
                        else for (Address to:ins.getFlows()) {
                            if (body.contains(to) && to.compareTo(ins.getMinAddress())<0) back++;
                        }
                    }
                    for (var ref:ins.getReferencesFrom()) {
                        var rt=ref.getReferenceType();
                        if (!rt.isRead() && !rt.isWrite()) continue;
                        var addr=ref.getToAddress();
                        if (!addr.isMemoryAddress()) continue;
                        var block=memory.getBlock(addr);
                        if (block==null || !block.isWrite() || block.isExecute()) continue;
                        if (access.size()>1_000_000) throw new IllegalStateException("Too many static data references");
                        var slot=access.computeIfAbsent(addr,k -> new Access());
                        if (rt.isRead()) {read++;slot.readers.add(id);}
                        if (rt.isWrite()) {write++;slot.writers.add(id);}
                    }
                }
            }
            lines.add(id+","+count+","+back+","+switches+","+compare+","+move+","+packed+","+read+","+write);
        }
        var inbound=new HashMap<Integer,TreeSet<Integer>>();
        var outbound=new HashMap<Integer,TreeSet<Integer>>();
        for (var a:access.values()) {
            if (a.writers.size()!=1 || a.readers.size()>32) continue;
            int writer=a.writers.iterator().next();
            for (int reader:a.readers) {
                if (reader==writer) continue;
                inbound.computeIfAbsent(reader,k -> new TreeSet<>()).add(writer);
                outbound.computeIfAbsent(writer,k -> new TreeSet<>()).add(reader);
            }
        }
        try (var out=Files.newBufferedWriter(file, StandardOpenOption.CREATE_NEW)) {
            int n=0;
            for (String line:lines) {
                n++;
                out.write(line+","+joinIds(inbound.get(n))+","+joinIds(outbound.get(n))+"\n");
            }
        }
        println("WALK_FLOW="+id);
    }

    private String joinIds(Set<Integer> values) {
        var s=new StringJoiner(" ");
        if (values!=null) for (int n:values) s.add(Integer.toString(n));
        return s.toString();
    }

    @Override public void run() throws Exception {
        String[] args = getScriptArgs();
        if (args.length==0 && analysisTimeoutOccurred()) throw new IllegalStateException("Inventory timeout");
        String key = inventory();
        println("WALK_INDEX="+key);
        if (args.length==0) return;
        if (!key.equals(args[0])) throw new IllegalStateException("Inventory changed");
        Path dir = Path.of(args[1]);
        if (args.length==3 && args[2].equals("flow")) {
            flow(dir);
            return;
        }
        int first = args.length==3 ? 0 : Integer.parseInt(args[2]);
        int end = args.length==3 ? 0 : Integer.parseInt(args[3]);
        long stop = System.nanoTime()+3_600_000_000_000L;
        decompiler.toggleCCode(false);
        decompiler.toggleSyntaxTree(true);
        if (!decompiler.openProgram(currentProgram)) throw new IllegalStateException("Decompiler unavailable");
        int i=first;
        try {
            if (args.length==3) {
                supplement(dir,Path.of(args[2]),key);
                return;
            }
            while (i<end && System.nanoTime()<stop) {
                int start=i;
                var rows = new StringBuilder("walk1,"+key+"\n");
                while (i<end && i-start<BATCH && System.nanoTime()<stop) {
                    monitor.checkCancelled();
                    measure(i,rows);
                    i++;
                }
                if (i>start) publish(dir,start,rows);
                decompiler.flushCache();
            }
        } finally { decompiler.dispose(); }
        println("WALK_NEXT="+i);
    }
}
