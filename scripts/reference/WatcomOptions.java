import ghidra.app.script.GhidraScript;
import java.util.*;
public class WatcomOptions extends GhidraScript { public void run() throws Exception {
 Map<String,String> o=getCurrentAnalysisOptionsAndValues(currentProgram);
 for(String k:o.keySet()) if(k.contains("Param")||k.contains("Conven")||k.contains("Float")) println(k+"="+o.get(k));
 setAnalysisOption(currentProgram,"Decompiler Parameter ID","true");
 setAnalysisOption(currentProgram,"Decompiler Parameter ID.Prototype Evaluation","__watcall");
}}
