contract Invalid {
    // broken declarations
    uint public ;
    function broken(uint[) external {}
    function valid() external {}
}
