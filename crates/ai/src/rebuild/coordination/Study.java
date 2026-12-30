// Measure references to a caller-supplied list of concepts. No addresses or target text are exported.
//@category GameFormat
import ghidra.app.script.GhidraScript;
import ghidra.app.decompiler.DecompInterface;
import ghidra.program.model.address.Address;
import ghidra.program.model.listing.*;
import ghidra.program.model.mem.MemoryBlock;
import ghidra.program.model.pcode.*;
import java.nio.file.Files;
import java.nio.charset.StandardCharsets;
import java.util.*;

public class Study extends GhidraScript {
    private final Map<String,Integer> terms = new LinkedHashMap<>();
    private final Map<Address,Integer> hits = new TreeMap<>();
    private final Map<Address,Integer> handlers = new LinkedHashMap<>();
    private final Map<Address,Integer> helpers = new LinkedHashMap<>();
    private final Set<Address> callees = new LinkedHashSet<>();
    private final DecompInterface decompiler = new DecompInterface();
    private int[] labels, tables, code, names, paired;
    private int remaining = 256;
    private int[] ascii, narrowBytes, wideBytes;
    private long deadline;

    private static String key(String word) {
        return word.replace("_","").replace("-","").toLowerCase(Locale.ROOT);
    }
    private static int id(Map<Address,Integer> ids, Address address) {
        return ids.computeIfAbsent(address, a -> ids.size()+1);
    }
    private void emit(String type, String value) {
        println("PROBE " + type + "=" + value);
    }
    // Scan initialized data only. Exact whole identifiers, including either case and separators.
    private void scan(byte[] b, Address base, int width) throws Exception {
        for (int i=0; i+width<=b.length;) {
            int from=i;
            while (i+width<=b.length && b[i]>=32 && b[i]<=126 && (width==1 || b[i+1]==0)) i+=width;
            if (i-from>=3*width && i-from<=120*width && i+width<=b.length && b[i]==0 && (width==1 || b[i+1]==0)) {
                String s = new String(b,from,i-from,width==1?StandardCharsets.US_ASCII:StandardCharsets.UTF_16LE);
                Integer index=terms.get(key(s));
                if (index!=null && hits.putIfAbsent(base.add(from),index)==null) {
                    labels[index]++;
                    if (width==1) { ascii[index]++; narrowBytes[index]+=i-from; }
                    else wideBytes[index]+=i-from;
                }
            }
            i+=width;
        }
    }
    private Address reference(Instruction ins, boolean write) {
        for (var ref:ins.getReferencesFrom()) {
            Address to=ref.getToAddress();
            if (!to.isMemoryAddress() || ref.getReferenceType().isWrite()!=write) continue;
            MemoryBlock block=currentProgram.getMemory().getBlock(to);
            if (block!=null && (write ? block.isWrite() && !block.isExecute() : block.isExecute())) return to;
        }
        return null;
    }
    // An x64 registration candidate must store the name, then a code pointer in the same
    // small record. Stop at control transfers other than calls. This is not a call edge.
    private void inspect(Address source, int index) throws Exception {
        var listing=currentProgram.getListing();
        var load=listing.getInstructionAt(source);
        if (load==null) return;
        code[index]++;
        if (!load.getMnemonicString().equalsIgnoreCase("LEA") || load.getRegister(0)==null) return;
        var store=load.getNext();
        if (store==null || !load.getRegister(0).equals(store.getRegister(1))) return;
        Address first=reference(store,true);
        if (first==null) return;
        names[index]++;
        var prev=store;
        for(int step=0;step<24;step++) {
            if (prev.getFallThrough()==null || prev.getFlowType().isJump()) break;
            var ins=listing.getInstructionAt(prev.getFallThrough());
            if (ins==null) break;
            if (prev.getMnemonicString().equalsIgnoreCase("LEA") && prev.getRegister(0)!=null &&
                prev.getRegister(0).equals(ins.getRegister(1)) && ins.getMnemonicString().equalsIgnoreCase("MOV")) {
                Address to=reference(ins,true);
                Address target=reference(prev,false);
                if (to==null || !to.getAddressSpace().equals(first.getAddressSpace())) break;
                long gap=to.subtract(first);
                if (gap<=0 || gap>96) break;
                if (target!=null) {
                    paired[index]++;
                    emit("bind",index+","+id(handlers,target)+","+gap);
                    return;
                }
            }
            prev=ins;
        }
    }
    // Finish recovery in the disposable database before decompiling any candidates.
    private void recover() throws Exception {
        var manager=currentProgram.getFunctionManager();
        int budget=24;
        for (var e:handlers.entrySet()) {
            monitor.checkCancelled();
            Address a=e.getKey();
            if (manager.getFunctionAt(a)!=null) continue;
            int status=2;
            if (manager.getFunctionContaining(a)==null) {
                status=3;
                if (budget>0) {
                    budget--;
                    status=4;
                    if ((currentProgram.getListing().getInstructionAt(a)!=null || disassemble(a))
                        && createFunction(a,null)!=null) status=1;
                }
            }
            emit("recovery",e.getValue()+","+status);
        }
    }
    private void unavailable(String label, int number, int depth, int reason) {
        emit("miss",depth+","+number+","+reason);
        emit(label,number+",0");
    }
    private void profile(Address a, int number, int depth) throws Exception {
        monitor.checkCancelled();
        Function f=currentProgram.getFunctionManager().getFunctionAt(a);
        String label=depth==0?"fn":depth==1?"child":"leaf";
        if (f==null) { unavailable(label,number,depth,1); return; }
        long bodyBytes=f.getBody().getNumAddresses();
        if (bodyBytes>16384) { unavailable(label,number,depth,2); return; }
        if (remaining<=0) { unavailable(label,number,depth,3); return; }
        long seconds=(deadline-System.nanoTime())/1_000_000_000L;
        if (seconds<1) { unavailable(label,number,depth,4); return; }
        remaining--;
        int timeout=(int)Math.min(seconds,bodyBytes>=8192 ? 12 : 3);
        var r=decompiler.decompileFunction(f,timeout,monitor);
        var hf=r.getHighFunction();
        if (hf==null) { unavailable(label,number,depth,r.isTimedOut()?5:6); return; }
        int readBytes=0,writeBytes=0,calls=0;
        int ops=0,reads=0,writes=0,branches=0,indirect=0,math=0,cmp=0,returns=0,viaCall=0,viaMath=0;
        Set<Integer> dests=new LinkedHashSet<>();
        var it=hf.getPcodeOps();
        while (it.hasNext()) {
            var op=it.next();
            ops++;
            switch(op.getOpcode()) {
                case PcodeOp.LOAD -> { reads++; readBytes+=op.getOutput().getSize(); }
                case PcodeOp.STORE -> {
                    writes++;
                    writeBytes+=op.getInput(2).getSize();
                    if (depends(op.getInput(2),0,1)) viaMath++;
                }
                case PcodeOp.CBRANCH -> branches++;
                case PcodeOp.CALLIND -> indirect++;
                case PcodeOp.CALL -> {
                    calls++;
                    Address dest=op.getInput(0).getAddress();
                    if (dest.isMemoryAddress()) {
                        dests.add(id(helpers,dest));
                        if (depth==0 && callees.size()<192) callees.add(dest);
                    }
                }
                case PcodeOp.FLOAT_ADD,PcodeOp.FLOAT_SUB,PcodeOp.FLOAT_MULT,PcodeOp.FLOAT_DIV,PcodeOp.FLOAT_SQRT -> math++;
                case PcodeOp.FLOAT_LESS,PcodeOp.FLOAT_LESSEQUAL,PcodeOp.FLOAT_EQUAL,PcodeOp.FLOAT_NOTEQUAL -> cmp++;
                case PcodeOp.RETURN -> {
                    if (op.getNumInputs()>1) {
                        returns++;
                        if (depends(op.getInput(1),0,2)) viaCall++;
                    }
                }
            }
        }
        StringBuilder row=new StringBuilder(number+","+ops+","+reads+","+writes+","+branches+","+indirect+","+math+","+cmp+","+returns+","+viaCall+","+viaMath);
        for (int d:dests.stream().limit(24).toList()) row.append(",").append(d);
        emit(label,row.toString());
        int instructions=0, bytes=0;
        var seq=currentProgram.getListing().getInstructions(f.getBody(),true);
        while(seq.hasNext()) {
            bytes+=seq.next().getLength();
            instructions++;
        }
        String tag=depth+","+number;
        emit("size",tag+","+f.getBody().getNumAddresses()+","+instructions+","+bytes+","+readBytes+","+writeBytes+","+calls+","+dests.size());
        detail(hf,tag);
    }
    // At most four data-flow steps. Do not walk through memory or across a call boundary.
    private boolean depends(Varnode v,int depth,int kind) {
        if (depth>4 || v==null || v.getDef()==null) return false;
        var op=v.getDef();
        switch(op.getOpcode()) {
            case PcodeOp.CALL, PcodeOp.CALLIND: return kind==2;
            case PcodeOp.FLOAT_ADD, PcodeOp.FLOAT_SUB, PcodeOp.FLOAT_MULT, PcodeOp.FLOAT_DIV, PcodeOp.FLOAT_SQRT: return kind==1;
            case PcodeOp.LOAD, PcodeOp.STORE: return false;
        }
        for(int i=0;i<Math.min(3,op.getNumInputs());i++) if(depends(op.getInput(i),depth+1,kind)) return true;
        return false;
    }
    private boolean edge(Varnode v, int depth, int... wanted) {
        if (depth>5 || v==null || v.getDef()==null) return false;
        var op=v.getDef();
        for(int target:wanted) if (op.getOpcode()==target) return true;
        switch (op.getOpcode()) {
            case PcodeOp.LOAD, PcodeOp.STORE, PcodeOp.CALL, PcodeOp.CALLIND: return false;
        }
        for(int i=0;i<Math.min(3,op.getNumInputs());i++)
            if(edge(op.getInput(i),depth+1,wanted)) return true;
        return false;
    }
    private void detail(HighFunction hf, String tag) throws Exception {
        int differences=0,pairs=0,triples=0,bound=0,plus=0,minus=0,mul=0,div=0,sqrt=0,sumprod=0,square=0,compar=0,abs=0;
        int checkCall=0,checkRead=0,checkFloat=0,checkMask=0,retZero=0,retOne=0,retOther=0;
        int storesFromCall=0, storesFromRead=0, intChange=0;
        var it=hf.getPcodeOps();
        while(it.hasNext()){
            var op=it.next();
            switch(op.getOpcode()) {
                case PcodeOp.FLOAT_ADD -> {
                    plus++;
                    int n=squares(op.getOutput(),0);
                    if(n==2) pairs++;
                    if(n==3) triples++;
                    if(edge(op.getInput(0),0,PcodeOp.FLOAT_MULT) || edge(op.getInput(1),0,PcodeOp.FLOAT_MULT)) sumprod++;
                }
                case PcodeOp.FLOAT_SUB -> minus++;
                case PcodeOp.FLOAT_MULT -> {
                    mul++;
                    var src=op.getInput(0);
                    if(src.equals(op.getInput(1))) {
                        square++;
                        if(src.getDef()!=null && src.getDef().getOpcode()==PcodeOp.FLOAT_SUB) differences++;
                    }
                }
                case PcodeOp.FLOAT_DIV -> div++;
                case PcodeOp.FLOAT_SQRT -> sqrt++;
                case PcodeOp.FLOAT_ABS -> abs++;
                case PcodeOp.FLOAT_LESS, PcodeOp.FLOAT_LESSEQUAL, PcodeOp.FLOAT_EQUAL, PcodeOp.FLOAT_NOTEQUAL -> {
                    compar++;
                    if(squares(op.getInput(0),0)>=2 || squares(op.getInput(1),0)>=2) bound++;
                }
                case PcodeOp.CBRANCH -> {
                    Varnode c=op.getInput(1);
                    if(edge(c,0,PcodeOp.CALL,PcodeOp.CALLIND)) checkCall++;
                    if(edge(c,0,PcodeOp.LOAD)) checkRead++;
                    if(edge(c,0,PcodeOp.FLOAT_LESS,PcodeOp.FLOAT_LESSEQUAL,PcodeOp.FLOAT_EQUAL,PcodeOp.FLOAT_NOTEQUAL)) checkFloat++;
                    if(edge(c,0,PcodeOp.INT_AND)) checkMask++;
                }
                case PcodeOp.RETURN -> {
                    if(op.getNumInputs()<2) break;
                    Varnode v=op.getInput(1);
                    if(v.isConstant() && v.getOffset()==0) retZero++;
                    else if(v.isConstant() && v.getOffset()==1) retOne++;
                    else retOther++;
                }
                case PcodeOp.STORE -> {
                    Varnode v=op.getInput(2);
                    if(edge(v,0,PcodeOp.CALL,PcodeOp.CALLIND)) storesFromCall++;
                    if(edge(v,0,PcodeOp.LOAD)) storesFromRead++;
                    if(edge(v,0,PcodeOp.INT_ADD,PcodeOp.INT_SUB)) intChange++;
                }
            }
        }
        emit("detail",tag+","+plus+","+minus+","+mul+","+div+","+sqrt+","+sumprod+","+square+","+compar+","+abs+","+
            checkCall+","+checkRead+","+checkFloat+","+checkMask+","+retZero+","+retOne+","+retOther+","+storesFromCall+","+storesFromRead+","+intChange+","+differences+","+pairs+","+triples+","+bound);
    }
    private int squares(Varnode v, int depth) {
        if(depth>9 || v==null || v.getDef()==null) return 0;
        var op=v.getDef();
        switch(op.getOpcode()) {
            case PcodeOp.COPY: return squares(op.getInput(0),depth+1);
            case PcodeOp.FLOAT_ADD: {
                int a=squares(op.getInput(0),depth+1);
                int b=squares(op.getInput(1),depth+1);
                return a>0 && b>0 ? a+b : 0;
            }
            case PcodeOp.FLOAT_MULT: return op.getInput(0).equals(op.getInput(1))?1:0;
            default: return 0;
        }
    }
    @Override public void run() throws Exception {
        var file=java.nio.file.Path.of(getScriptArgs()[0]);
        for(String s:Files.readAllLines(file,StandardCharsets.US_ASCII)) {
            if (!s.matches("[A-Za-z0-9_]{3,96}") || terms.size()>=320 || terms.putIfAbsent(key(s),terms.size())!=null)
                throw new IllegalArgumentException("Invalid concept list");
        }
        int n=terms.size();
        ascii=new int[n]; narrowBytes=new int[n]; wideBytes=new int[n];
        labels=new int[n]; tables=new int[n]; code=new int[n]; names=new int[n]; paired=new int[n];
        Map<Address,byte[]> data=new LinkedHashMap<>();
        int budget=16*1024*1024;
        for(var block:currentProgram.getMemory().getBlocks()) {
            if(!block.isInitialized() || block.isExecute() || !Set.of(".rdata",".data").contains(block.getName()) || budget==0) continue;
            byte[] b=new byte[(int)Math.min(budget,block.getSize())];
            int count=block.getBytes(block.getStart(),b);
            budget-=count;
            if(count!=b.length) b=Arrays.copyOf(b,count);
            data.put(block.getStart(),b);
            scan(b,block.getStart(),1);
            scan(b,block.getStart(),2);
        }
        Map<Long,Integer> ptrs=new HashMap<>();
        hits.forEach((a,i)->ptrs.put(a.getOffset(),i));
        for(byte[] b:data.values()){
            var buffer=java.nio.ByteBuffer.wrap(b).order(java.nio.ByteOrder.LITTLE_ENDIAN);
            while(buffer.remaining()>=8){
                Integer i=ptrs.get(buffer.getLong());
                if (i!=null) tables[i]++;
            }
        }
        for(var e:hits.entrySet()){
            monitor.checkCancelled();
            var it=currentProgram.getReferenceManager().getReferencesTo(e.getKey());
            int limit=256;
            while(it.hasNext() && limit-->0) inspect(it.next().getFromAddress(),e.getValue());
        }
        for(int i=0;i<n;i++) {
            emit("term",i+","+labels[i]+","+tables[i]+","+code[i]+","+names[i]+","+paired[i]);
            emit("span",i+","+ascii[i]+","+narrowBytes[i]+","+(labels[i]-ascii[i])+","+wideBytes[i]);
        }
        recover();
        deadline=System.nanoTime()+110_000_000_000L;
        decompiler.toggleCCode(false);
        decompiler.toggleSyntaxTree(true);
        if(!decompiler.openProgram(currentProgram)) throw new IllegalStateException("Decompiler unavailable");
        try {
            for(var e:handlers.entrySet()) profile(e.getKey(),e.getValue(),0);
            for(var a:callees) profile(a,helpers.get(a),1);
            // Freeze the frontier. Newly discovered destinations are never recursively expanded.
            var next=helpers.keySet().stream().filter(a -> !callees.contains(a)).limit(128).toList();
            for(var a:next) profile(a,helpers.get(a),2);
            emit("levels",next.size()+","+helpers.size());
        } finally {decompiler.dispose();}
        emit("done",n+","+(16*1024*1024-budget)+","+handlers.size()+","+callees.size());
    }
}
